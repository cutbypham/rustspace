#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("RustSpace currently supports Windows only.");
}

#[cfg(windows)]
mod windows_app {
    use eframe::egui;
    use serde::{Deserialize, Serialize};
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::sync::{Arc, OnceLock, RwLock};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, HWND,
        LPARAM, LRESULT, POINT, WPARAM,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteValueW, RegSetValueExW,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
        NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, SetCurrentProcessExplicitAppUserModelID,
        Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
        GetMessageW, HICON, LR_DEFAULTCOLOR, MF_STRING, MSG, PostMessageW, PostQuitMessage,
        RegisterClassW, SW_RESTORE, SendMessageW, SetForegroundWindow, ShowWindow, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE, WM_CONTEXTMENU,
        WM_COPYDATA, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
    };

    type Bool = i32;
    type Dword = u32;
    type Uint = u32;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;
    type Hhook = *mut c_void;
    type Hinstance = *mut c_void;

    #[repr(C)]
    struct CopyDataStruct {
        dw_data: usize,
        cb_data: u32,
        lp_data: *mut c_void,
    }

    const WH_KEYBOARD_LL: i32 = 13;
    const HC_ACTION: i32 = 0;
    const WM_KEYDOWN: Uint = 0x0100;
    const WM_KEYUP: Uint = 0x0101;
    const WM_SYSKEYDOWN: Uint = 0x0104;
    const WM_SYSKEYUP: Uint = 0x0105;
    const LLKHF_INJECTED: Dword = 0x10;
    const INPUT_KEYBOARD: Dword = 1;
    const KEYEVENTF_EXTENDEDKEY: Dword = 0x0001;
    const KEYEVENTF_KEYUP: Dword = 0x0002;
    const MAPVK_VK_TO_VSC: Uint = 0;
    const WM_NULL: u32 = 0x0000;
    const WM_TIMER: u32 = 0x0113;
    const WM_POWERBROADCAST: u32 = 0x0218;
    const PBT_APMRESUMESUSPEND: usize = 0x0007;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
    const RECONCILE_TIMER_ID: usize = 1;
    const RECONCILE_INTERVAL_MS: Uint = 2_000;
    const PROCESS_QUERY_LIMITED_INFORMATION: Dword = 0x1000;
    const ERROR_ACCESS_DENIED: Dword = 5;
    const MOVEFILE_REPLACE_EXISTING: Dword = 0x0001;
    const MOVEFILE_WRITE_THROUGH: Dword = 0x0008;

    const VK_SPACE: u32 = 0x20;
    const VK_BACK: u32 = 0x08;
    const VK_TAB: u32 = 0x09;
    const VK_RETURN: u32 = 0x0d;
    const VK_ESCAPE: u32 = 0x1b;
    const VK_PRIOR: u32 = 0x21;
    const VK_NEXT: u32 = 0x22;
    const VK_END: u32 = 0x23;
    const VK_HOME: u32 = 0x24;
    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    const VK_DOWN: u32 = 0x28;
    const VK_INSERT: u32 = 0x2d;
    const VK_DELETE: u32 = 0x2e;
    const VK_SNAPSHOT: u32 = 0x2c;

    const TRAY_MESSAGE: u32 = WM_APP + 17;
    const AGENT_QUIT_MESSAGE: u32 = WM_APP + 18;
    const SET_ENABLED_MESSAGE: u32 = WM_APP + 19;
    const APPLY_SETTINGS_COPYDATA: usize = 1;
    const MENU_SHOW: i32 = 1;
    const MENU_EXIT: i32 = 2;
    const AGENT_MUTEX_NAME: &str = "Local\\RustSpace.Agent.SingleInstance";
    const UI_MUTEX_NAME: &str = "Local\\RustSpace.Settings.SingleInstance";
    const TRAY_WINDOW_CLASS: &str = "RustSpaceTrayHost";
    const SETTINGS_WINDOW_TITLE: &str = "RustSpace";
    const GITHUB_LATEST_RELEASE: &str =
        "https://api.github.com/repos/cutbypham/rustspace/releases/latest";
    const GITHUB_RELEASE_DOWNLOAD_PREFIX: &str =
        "https://github.com/cutbypham/rustspace/releases/download/";
    static GUI_CONTEXT: OnceLock<egui::Context> = OnceLock::new();
    static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
    struct Binding {
        input: u32,
        output: u32,
        #[serde(default)]
        modifiers: Modifiers,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
    struct Modifiers {
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        alt: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        win: bool,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
    enum AppTheme {
        #[default]
        Light,
        Dark,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
    struct Settings {
        #[serde(default = "default_enabled")]
        enabled: bool,
        #[serde(default = "default_enabled")]
        start_with_windows: bool,
        #[serde(default)]
        theme: AppTheme,
        #[serde(default = "default_bindings")]
        bindings: Vec<Binding>,
    }

    #[derive(Clone)]
    struct KeyChoice {
        vk: u32,
        label: String,
    }

    #[derive(Deserialize)]
    struct GithubRelease {
        tag_name: String,
        assets: Vec<GithubReleaseAsset>,
    }

    #[derive(Deserialize)]
    struct GithubReleaseAsset {
        name: String,
        browser_download_url: String,
    }

    enum UpdateResult {
        UpToDate(String),
        InstallerStarted(String),
    }

    fn default_enabled() -> bool {
        true
    }

    fn default_bindings() -> Vec<Binding> {
        let win_ctrl = Modifiers {
            ctrl: true,
            win: true,
            ..Modifiers::default()
        };
        vec![
            Binding {
                input: 0x41,
                output: 0x31,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x53,
                output: 0x32,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x44,
                output: 0x33,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x46,
                output: 0x34,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x51,
                output: 0x35,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x57,
                output: 0x36,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x45,
                output: 0x37,
                modifiers: win_ctrl,
            },
            Binding {
                input: 0x52,
                output: 0x38,
                modifiers: win_ctrl,
            },
            Binding {
                input: VK_INSERT,
                output: VK_BACK,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x47,
                output: VK_DELETE,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x48,
                output: VK_LEFT,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x4a,
                output: VK_DOWN,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x4b,
                output: VK_UP,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x4c,
                output: VK_RIGHT,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x49,
                output: VK_HOME,
                modifiers: Modifiers::default(),
            },
            Binding {
                input: 0x4f,
                output: VK_END,
                modifiers: Modifiers::default(),
            },
        ]
    }

    fn default_settings() -> Settings {
        Settings {
            enabled: true,
            start_with_windows: true,
            theme: AppTheme::Light,
            bindings: default_bindings(),
        }
    }

    fn key_choices() -> Vec<KeyChoice> {
        let mut keys = Vec::new();
        for vk in 0x41..=0x5a {
            keys.push(KeyChoice {
                vk,
                label: char::from_u32(vk).unwrap().to_string(),
            });
        }
        for vk in 0x30..=0x39 {
            keys.push(KeyChoice {
                vk,
                label: char::from_u32(vk).unwrap().to_string(),
            });
        }
        for (vk, label) in [
            (0xba, ";"),
            (0xbb, "="),
            (0xbc, ","),
            (0xbd, "-"),
            (0xbe, "."),
            (0xbf, "/"),
            (0xc0, "`"),
            (0xdb, "["),
            (0xdc, "\\"),
            (0xdd, "]"),
            (0xde, "'"),
            (VK_BACK, "Backspace"),
            (VK_TAB, "Tab"),
            (VK_RETURN, "Enter"),
            (VK_ESCAPE, "Escape"),
            (VK_SPACE, "Space"),
            (VK_PRIOR, "Page Up"),
            (VK_NEXT, "Page Down"),
            (VK_HOME, "Home"),
            (VK_END, "End"),
            (VK_LEFT, "Left"),
            (VK_UP, "Up"),
            (VK_RIGHT, "Right"),
            (VK_DOWN, "Down"),
            (VK_INSERT, "Insert"),
            (VK_DELETE, "Delete"),
            (VK_SNAPSHOT, "Print Screen"),
        ] {
            keys.push(KeyChoice {
                vk,
                label: label.to_string(),
            });
        }
        for vk in 0x70..=0x7b {
            keys.push(KeyChoice {
                vk,
                label: format!("F{}", vk - 0x6f),
            });
        }
        keys
    }

    fn key_label(keys: &[KeyChoice], vk: u32) -> String {
        keys.iter()
            .find(|key| key.vk == vk)
            .map(|key| key.label.clone())
            .unwrap_or_else(|| format!("Unknown ({vk:#04x})"))
    }

    fn egui_key_to_vk(key: egui::Key) -> Option<u32> {
        match key {
            egui::Key::Backspace => Some(VK_BACK),
            egui::Key::Tab => Some(VK_TAB),
            egui::Key::Enter => Some(VK_RETURN),
            egui::Key::Escape => Some(VK_ESCAPE),
            egui::Key::Space => Some(VK_SPACE),
            egui::Key::ArrowLeft => Some(VK_LEFT),
            egui::Key::ArrowUp => Some(VK_UP),
            egui::Key::ArrowRight => Some(VK_RIGHT),
            egui::Key::ArrowDown => Some(VK_DOWN),
            egui::Key::Insert => Some(VK_INSERT),
            egui::Key::Delete => Some(VK_DELETE),
            egui::Key::Home => Some(VK_HOME),
            egui::Key::End => Some(VK_END),
            egui::Key::PageUp => Some(VK_PRIOR),
            egui::Key::PageDown => Some(VK_NEXT),
            egui::Key::Colon | egui::Key::Semicolon => Some(0xba),
            egui::Key::Equals | egui::Key::Plus => Some(0xbb),
            egui::Key::Comma => Some(0xbc),
            egui::Key::Minus => Some(0xbd),
            egui::Key::Period => Some(0xbe),
            egui::Key::Slash | egui::Key::Questionmark => Some(0xbf),
            egui::Key::Backtick => Some(0xc0),
            egui::Key::OpenBracket | egui::Key::OpenCurlyBracket => Some(0xdb),
            egui::Key::Backslash | egui::Key::Pipe => Some(0xdc),
            egui::Key::CloseBracket | egui::Key::CloseCurlyBracket => Some(0xdd),
            egui::Key::Quote => Some(0xde),
            egui::Key::Num0 => Some(0x30),
            egui::Key::Num1 => Some(0x31),
            egui::Key::Num2 => Some(0x32),
            egui::Key::Num3 => Some(0x33),
            egui::Key::Num4 => Some(0x34),
            egui::Key::Num5 => Some(0x35),
            egui::Key::Num6 => Some(0x36),
            egui::Key::Num7 => Some(0x37),
            egui::Key::Num8 => Some(0x38),
            egui::Key::Num9 => Some(0x39),
            egui::Key::A => Some(0x41),
            egui::Key::B => Some(0x42),
            egui::Key::C => Some(0x43),
            egui::Key::D => Some(0x44),
            egui::Key::E => Some(0x45),
            egui::Key::F => Some(0x46),
            egui::Key::G => Some(0x47),
            egui::Key::H => Some(0x48),
            egui::Key::I => Some(0x49),
            egui::Key::J => Some(0x4a),
            egui::Key::K => Some(0x4b),
            egui::Key::L => Some(0x4c),
            egui::Key::M => Some(0x4d),
            egui::Key::N => Some(0x4e),
            egui::Key::O => Some(0x4f),
            egui::Key::P => Some(0x50),
            egui::Key::Q => Some(0x51),
            egui::Key::R => Some(0x52),
            egui::Key::S => Some(0x53),
            egui::Key::T => Some(0x54),
            egui::Key::U => Some(0x55),
            egui::Key::V => Some(0x56),
            egui::Key::W => Some(0x57),
            egui::Key::X => Some(0x58),
            egui::Key::Y => Some(0x59),
            egui::Key::Z => Some(0x5a),
            egui::Key::F1 => Some(0x70),
            egui::Key::F2 => Some(0x71),
            egui::Key::F3 => Some(0x72),
            egui::Key::F4 => Some(0x73),
            egui::Key::F5 => Some(0x74),
            egui::Key::F6 => Some(0x75),
            egui::Key::F7 => Some(0x76),
            egui::Key::F8 => Some(0x77),
            egui::Key::F9 => Some(0x78),
            egui::Key::F10 => Some(0x79),
            egui::Key::F11 => Some(0x7a),
            egui::Key::F12 => Some(0x7b),
            _ => None,
        }
    }

    fn key_picker(
        ui: &mut egui::Ui,
        id: (&'static str, usize),
        selected: &mut u32,
        choices: &[KeyChoice],
        source_only: bool,
        capture_active: bool,
        duplicate: bool,
        column_width: f32,
        palette: &UiPalette,
    ) -> (bool, bool) {
        let mut capture_clicked = false;
        let mut menu_open = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let label = if capture_active {
                "Press key…".to_string()
            } else {
                key_label(choices, *selected)
            };
            let mut button = egui::Button::selectable(capture_active, label);
            if duplicate {
                button = button.stroke(egui::Stroke::new(1.5, palette.warning));
            }
            let button_width = (column_width - 24.0).max(70.0);
            let response = ui
                .add_sized([button_width, 23.0], button)
                .on_hover_text("Click, then press a physical key to capture");
            if response.clicked() {
                capture_clicked = true;
            }

            let menu = egui::ComboBox::from_id_salt(("key_menu", id.0, id.1))
                .width(24.0)
                .selected_text("")
                .show_ui(ui, |ui| {
                    let typed_vk = ui.ctx().input(|input| {
                        input.events.iter().find_map(|event| match event {
                            egui::Event::Key {
                                key,
                                pressed: true,
                                repeat: false,
                                ..
                            } => egui_key_to_vk(*key).filter(|vk| {
                                !matches!(
                                    *vk,
                                    VK_ESCAPE
                                        | VK_RETURN
                                        | VK_TAB
                                        | VK_LEFT
                                        | VK_UP
                                        | VK_RIGHT
                                        | VK_DOWN
                                )
                            }),
                            _ => None,
                        })
                    });
                    for key in choices
                        .iter()
                        .filter(|key| !source_only || key.vk != VK_SPACE)
                    {
                        let response = ui.selectable_value(selected, key.vk, &key.label);
                        if typed_vk == Some(key.vk) {
                            response.request_focus();
                        }
                    }
                });
            menu_open = menu.inner.is_some();
        });
        (capture_clicked, menu_open)
    }

    struct UiPalette {
        muted: egui::Color32,
        success: egui::Color32,
        warning: egui::Color32,
        error: egui::Color32,
    }

    fn ui_palette(theme: AppTheme) -> UiPalette {
        let rgb = egui::Color32::from_rgb;
        match theme {
            AppTheme::Light => UiPalette {
                muted: rgb(91, 107, 133),
                success: rgb(0, 132, 94),
                warning: rgb(176, 77, 0),
                error: rgb(179, 38, 30),
            },
            AppTheme::Dark => UiPalette {
                muted: rgb(170, 181, 202),
                success: rgb(101, 220, 174),
                warning: rgb(255, 183, 105),
                error: rgb(255, 180, 171),
            },
        }
    }

    fn apply_theme(ctx: &egui::Context, theme: AppTheme) {
        let egui_theme = match theme {
            AppTheme::Light => egui::Theme::Light,
            AppTheme::Dark => egui::Theme::Dark,
        };
        let mut style = ctx.style_of(egui_theme).as_ref().clone();
        style.spacing.item_spacing = egui::vec2(6.0, 3.0);
        style.spacing.button_padding = egui::vec2(6.0, 1.0);
        style.spacing.interact_size = egui::vec2(34.0, 19.0);
        style.spacing.combo_height = 22.0;
        ctx.set_style_of(egui_theme, style);
        ctx.set_theme(egui_theme);
    }

    fn config_path() -> Result<PathBuf, String> {
        let app_data = std::env::var_os("APPDATA")
            .ok_or_else(|| "Windows did not provide an APPDATA folder.".to_string())?;
        Ok(PathBuf::from(app_data)
            .join("RustSpace")
            .join("config.json"))
    }

    fn draft_path() -> Result<PathBuf, String> {
        let mut path = config_path()?;
        path.set_file_name("draft.json");
        Ok(path)
    }

    fn legacy_config_path() -> Result<PathBuf, String> {
        let app_data = std::env::var_os("APPDATA")
            .ok_or_else(|| "Windows did not provide an APPDATA folder.".to_string())?;
        Ok(PathBuf::from(app_data)
            .join("TouchCursorRust")
            .join("config.json"))
    }

    fn load_settings() -> (Settings, Option<String>) {
        let path = match config_path() {
            Ok(path) => path,
            Err(error) => return (default_settings(), Some(error)),
        };
        let (contents, migrated) = match std::fs::read_to_string(&path) {
            Ok(contents) => (contents, false),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let old_path = match legacy_config_path() {
                    Ok(path) => path,
                    Err(error) => return (default_settings(), Some(error)),
                };
                match std::fs::read_to_string(old_path) {
                    Ok(contents) => (contents, true),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        return (default_settings(), None);
                    }
                    Err(error) => {
                        return (
                            default_settings(),
                            Some(format!("Could not read saved settings: {error}")),
                        );
                    }
                }
            }
            Err(error) => {
                return (
                    default_settings(),
                    Some(format!("Could not read saved settings: {error}")),
                );
            }
        };
        let mut settings = match serde_json::from_str::<Settings>(&contents) {
            Ok(settings) => settings,
            Err(error) => {
                return (
                    default_settings(),
                    Some(format!("Could not read saved settings: {error}")),
                );
            }
        };
        let valid: HashSet<u32> = key_choices().into_iter().map(|key| key.vk).collect();
        let original_len = settings.bindings.len();
        settings.bindings.retain(|binding| {
            binding.input != VK_SPACE
                && valid.contains(&binding.input)
                && valid.contains(&binding.output)
        });
        let dropped_invalid = original_len.saturating_sub(settings.bindings.len());
        if settings.bindings.is_empty() {
            settings.bindings = default_bindings();
        }
        let notice = if dropped_invalid > 0 {
            Some(format!(
                "Skipped {dropped_invalid} invalid saved binding{}. Save to clean up config.json.",
                if dropped_invalid == 1 { "" } else { "s" }
            ))
        } else if migrated {
            Some("Loaded earlier settings. Save to move them to %APPDATA%\\RustSpace.".into())
        } else {
            None
        };
        (settings, notice)
    }

    fn write_file_atomic(path: &Path, contents: &str) -> Result<(), String> {
        let folder = path
            .parent()
            .ok_or_else(|| "Could not find the settings folder.".to_string())?;
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("Could not create settings folder: {error}"))?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("config.json");
        let tmp_path = folder.join(format!("{file_name}.{}.tmp", std::process::id()));
        std::fs::write(&tmp_path, contents)
            .map_err(|error| format!("Could not write temporary file: {error}"))?;
        let src_wide: Vec<u16> = tmp_path.as_os_str().encode_wide().chain(Some(0)).collect();
        let dst_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let moved = unsafe {
            MoveFileExW(
                src_wide.as_ptr(),
                dst_wide.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if moved == 0 {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!(
                "Could not atomically replace {} (Win32 error {}).",
                file_name,
                unsafe { GetLastError() }
            ));
        }
        Ok(())
    }

    fn save_settings(settings: &Settings) -> Result<(), String> {
        let path = config_path()?;
        let contents = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
        write_file_atomic(&path, &contents)
            .map_err(|error| format!("Could not save settings: {error}"))
    }

    fn load_draft() -> Option<Settings> {
        let contents = std::fs::read_to_string(draft_path().ok()?).ok()?;
        let mut settings = serde_json::from_str::<Settings>(&contents).ok()?;
        let valid: HashSet<u32> = key_choices().into_iter().map(|key| key.vk).collect();
        settings.bindings.retain(|binding| {
            binding.input != VK_SPACE
                && valid.contains(&binding.input)
                && valid.contains(&binding.output)
        });
        (!settings.bindings.is_empty()).then_some(settings)
    }

    fn save_draft(settings: &Settings) -> Result<(), String> {
        let path = draft_path()?;
        let contents = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
        write_file_atomic(&path, &contents)
            .map_err(|error| format!("Could not preserve unsaved changes: {error}"))
    }

    fn is_dev_build_exe(path: &Path) -> bool {
        if cfg!(debug_assertions) {
            return true;
        }
        let components: Vec<String> = path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
            .collect();
        components.iter().any(|c| c == "target")
            && components.iter().any(|c| c == "debug" || c == "release")
    }

    fn clear_draft() {
        let Ok(path) = draft_path() else {
            return;
        };
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {}
        }
    }

    fn set_start_with_windows(enabled: bool) -> Result<(), String> {
        let key_path: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let value_name: Vec<u16> = "RustSpace\0".encode_utf16().collect();
        let mut key = null_mut();
        let create_status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                key_path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        if create_status != 0 {
            return Err(format!(
                "Could not open the Windows startup setting ({create_status})."
            ));
        }

        let status = if enabled {
            let executable = std::env::current_exe()
                .map_err(|error| format!("Could not locate RustSpace.exe: {error}"));
            match executable {
                Ok(executable) => {
                    let mut command: Vec<u16> = vec![b'"' as u16];
                    command.extend(executable.as_os_str().encode_wide());
                    command.extend("\" --background\0".encode_utf16());
                    unsafe {
                        RegSetValueExW(
                            key,
                            value_name.as_ptr(),
                            0,
                            REG_SZ,
                            command.as_ptr().cast(),
                            (command.len() * size_of::<u16>()) as u32,
                        )
                    }
                }
                Err(error) => {
                    unsafe {
                        RegCloseKey(key);
                    }
                    return Err(error);
                }
            }
        } else {
            unsafe { RegDeleteValueW(key, value_name.as_ptr()) }
        };
        unsafe {
            RegCloseKey(key);
        }
        if status == 0 || (!enabled && status == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(format!(
                "Could not update the Windows startup setting ({status})."
            ))
        }
    }

    fn has_duplicate_inputs(bindings: &[Binding]) -> bool {
        let mut inputs = HashSet::new();
        bindings.iter().any(|binding| !inputs.insert(binding.input))
    }

    fn mapping_store() -> &'static RwLock<HashMap<u32, Binding>> {
        static MAP: OnceLock<RwLock<HashMap<u32, Binding>>> = OnceLock::new();
        MAP.get_or_init(|| RwLock::new(HashMap::new()))
    }

    static ENABLED: AtomicBool = AtomicBool::new(true);

    fn apply_settings(settings: &Settings) {
        if let Ok(mut map) = mapping_store().write() {
            map.clear();
            for binding in &settings.bindings {
                map.entry(binding.input).or_insert(*binding);
            }
        }
        ENABLED.store(settings.enabled, Ordering::Relaxed);
    }

    fn tray_window() -> HWND {
        let class_name: Vec<u16> = TRAY_WINDOW_CLASS.encode_utf16().chain(Some(0)).collect();
        unsafe { FindWindowW(class_name.as_ptr(), class_name.as_ptr()) }
    }

    fn notify_agent_settings(settings: &Settings) -> Result<(), String> {
        let hwnd = tray_window();
        if hwnd.is_null() {
            return Err("The RustSpace background app is not responding.".into());
        }
        let contents = serde_json::to_vec(settings).map_err(|error| error.to_string())?;
        let data = CopyDataStruct {
            dw_data: APPLY_SETTINGS_COPYDATA,
            cb_data: contents.len() as u32,
            lp_data: contents.as_ptr().cast_mut().cast(),
        };
        let accepted = unsafe {
            SendMessageW(
                hwnd,
                WM_COPYDATA,
                0,
                (&data as *const CopyDataStruct) as LPARAM,
            )
        };
        if accepted == 1 {
            Ok(())
        } else {
            Err("The RustSpace background app could not apply the settings.".into())
        }
    }

    fn notify_agent_enabled(enabled: bool) -> Result<(), String> {
        let hwnd = tray_window();
        if hwnd.is_null() {
            return Err("The RustSpace background app is not responding.".into());
        }
        let accepted =
            unsafe { SendMessageW(hwnd, SET_ENABLED_MESSAGE, if enabled { 1 } else { 0 }, 0) };
        if accepted == 1 {
            Ok(())
        } else {
            Err("The RustSpace background app could not apply the setting.".into())
        }
    }

    struct RustSpaceApp {
        settings: Settings,
        saved_settings: Settings,
        choices: Vec<KeyChoice>,
        notice: String,
        is_error: bool,
        capture_target: Option<(usize, BindingPart)>,
        scroll_to_bottom: bool,
        update_receiver: Option<Receiver<Result<UpdateResult, String>>>,
        update_status: Option<String>,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BindingPart {
        Input,
        Output,
    }

    impl RustSpaceApp {
        fn new(settings: Settings, saved_settings: Settings, notice: Option<String>) -> Self {
            Self {
                saved_settings,
                settings,
                choices: key_choices(),
                notice: notice.unwrap_or_else(|| "Changes take effect when you save.".into()),
                is_error: false,
                capture_target: None,
                scroll_to_bottom: false,
                update_receiver: None,
                update_status: None,
            }
        }

        fn has_unsaved_changes(&self) -> bool {
            self.settings != self.saved_settings
        }

        fn remove_duplicates(&mut self) {
            let mut seen = HashSet::new();
            self.settings
                .bindings
                .retain(|binding| seen.insert(binding.input));
            self.notice = "Duplicate trigger keys removed. Save to apply.".into();
            self.is_error = false;
        }

        fn capture_key(&mut self, ctx: &egui::Context) {
            let Some((row, part)) = self.capture_target else {
                return;
            };
            let event_key = ctx.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        ..
                    } => Some(*key),
                    _ => None,
                })
            });
            let Some(key) = event_key else {
                return;
            };
            if key == egui::Key::Escape {
                self.capture_target = None;
                return;
            }
            let Some(vk) = egui_key_to_vk(key) else {
                return;
            };
            if part == BindingPart::Input && vk == VK_SPACE {
                self.notice = "Space is reserved as the layer key.".into();
                self.is_error = true;
                self.capture_target = None;
                return;
            }
            if !self.choices.iter().any(|choice| choice.vk == vk) {
                return;
            }
            if let Some(binding) = self.settings.bindings.get_mut(row) {
                match part {
                    BindingPart::Input => binding.input = vk,
                    BindingPart::Output => binding.output = vk,
                }
                self.capture_target = None;
                self.is_error = false;
            }
        }

        fn save(&mut self) {
            if has_duplicate_inputs(&self.settings.bindings) {
                self.notice = "Each source key can only appear once.".into();
                self.is_error = true;
                return;
            }
            match save_settings(&self.settings) {
                Ok(()) => {
                    let agent_result = notify_agent_settings(&self.settings);
                    self.saved_settings = self.settings.clone();
                    clear_draft();
                    match (
                        set_start_with_windows(self.settings.start_with_windows),
                        agent_result,
                    ) {
                        (Ok(()), Ok(())) => {
                            self.notice = "Settings saved and applied.".into();
                            self.is_error = false;
                        }
                        (Err(error), _) => {
                            self.notice = format!(
                                "Settings saved, but startup could not be updated: {error}"
                            );
                            self.is_error = true;
                        }
                        (_, Err(error)) => {
                            self.notice =
                                format!("Settings saved, but could not be applied: {error}");
                            self.is_error = true;
                        }
                    }
                }
                Err(error) => {
                    self.notice = error;
                    self.is_error = true;
                }
            }
        }

        fn add_binding(&mut self) {
            let used: HashSet<u32> = self
                .settings
                .bindings
                .iter()
                .map(|binding| binding.input)
                .collect();
            if let Some(key) = self
                .choices
                .iter()
                .find(|key| key.vk != VK_SPACE && !used.contains(&key.vk))
            {
                self.settings.bindings.push(Binding {
                    input: key.vk,
                    output: VK_UP,
                    modifiers: Modifiers::default(),
                });
                self.scroll_to_bottom = true;
            } else {
                self.notice = "There are no unused source keys to add.".into();
                self.is_error = true;
            }
        }

        fn check_for_updates(&mut self) {
            let (sender, receiver) = mpsc::channel();
            self.update_receiver = Some(receiver);
            self.update_status = Some("Checking GitHub for updates…".into());
            let context = GUI_CONTEXT.get().cloned();
            std::thread::spawn(move || {
                let _ = sender.send(check_and_start_update());
                if let Some(context) = context {
                    context.request_repaint();
                }
            });
        }

        fn poll_update(&mut self) {
            let result =
                self.update_receiver
                    .as_ref()
                    .and_then(|receiver| match receiver.try_recv() {
                        Ok(result) => Some(result),
                        Err(TryRecvError::Empty) => None,
                        Err(TryRecvError::Disconnected) => Some(Err(
                            "The update check stopped before it could finish.".into(),
                        )),
                    });
            let Some(result) = result else {
                return;
            };
            self.update_receiver = None;
            match result {
                Ok(UpdateResult::UpToDate(version)) => {
                    self.update_status = Some(format!("RustSpace {version} is up to date."));
                }
                Ok(UpdateResult::InstallerStarted(version)) => {
                    self.update_status = Some(format!("Installing RustSpace {version}…"));
                    exit_application();
                }
                Err(error) => self.update_status = Some(error),
            }
        }
    }

    impl eframe::App for RustSpaceApp {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            if ui.input(|input| input.viewport().close_requested())
                && !EXIT_REQUESTED.load(Ordering::Relaxed)
            {
                if self.has_unsaved_changes() {
                    if let Err(error) = save_draft(&self.settings) {
                        self.notice = error;
                        self.is_error = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    }
                } else {
                    clear_draft();
                }
            }
            self.capture_key(&ctx);
            apply_theme(&ctx, self.settings.theme);
            let palette = ui_palette(self.settings.theme);
            let duplicates: Vec<u32> = {
                let mut seen = HashSet::new();
                self.settings
                    .bindings
                    .iter()
                    .filter_map(|binding| {
                        if seen.insert(binding.input) {
                            None
                        } else {
                            Some(binding.input)
                        }
                    })
                    .collect()
            };
            let duplicate_keys: HashSet<u32> = duplicates.iter().copied().collect();

            ui.painter().rect_filled(
                ui.max_rect(),
                egui::CornerRadius::ZERO,
                ui.visuals().panel_fill,
            );
            egui::Frame::central_panel(ui.style())
                .fill(ui.visuals().panel_fill)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    let mut remove_row = None;
                    ui.horizontal(|ui| {
                        ui.heading("RustSpace");
                        let (active_color, active_text) = if self.settings.enabled {
                            (palette.success, "Active")
                        } else {
                            (palette.muted, "Disabled")
                        };
                        draw_status_dot(ui, active_color);
                        ui.colored_label(active_color, active_text);
                    });
                    ui.label(
                        "Hold Space, then press a source key to send its mapped key or shortcut.",
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let mut enabled = self.settings.enabled;
                        if ui.checkbox(&mut enabled, "Enable RustSpace").changed() {
                            self.settings.enabled = enabled;
                            let mut persisted = self.saved_settings.clone();
                            persisted.enabled = enabled;
                            let save_result = save_settings(&persisted);
                            let agent_result = notify_agent_enabled(enabled);
                            match (save_result, agent_result) {
                                (Ok(()), Ok(())) => {
                                    self.saved_settings.enabled = enabled;
                                    self.notice = "Enable setting saved and applied.".into();
                                    self.is_error = false;
                                }
                                (Err(error), _) => {
                                    self.notice = format!(
                                        "Enable applied, but could not save to config.json: {error}"
                                    );
                                    self.is_error = true;
                                }
                                (Ok(()), Err(error)) => {
                                    self.saved_settings.enabled = enabled;
                                    self.notice = error;
                                    self.is_error = true;
                                }
                            }
                        }
                        ui.checkbox(
                            &mut self.settings.start_with_windows,
                            "Start RustSpace with Windows",
                        );
                        let current_theme = match self.settings.theme {
                            AppTheme::Light => "Light",
                            AppTheme::Dark => "Dark",
                        };
                        if ui.button(current_theme).clicked() {
                            self.settings.theme = match self.settings.theme {
                                AppTheme::Light => AppTheme::Dark,
                                AppTheme::Dark => AppTheme::Light,
                            };
                        }
                    });
                    if !duplicates.is_empty() {
                        let names = duplicates
                            .iter()
                            .map(|key| key_label(&self.choices, *key))
                            .collect::<Vec<_>>()
                            .join(", ");
                        egui::Frame::new()
                            .fill(if self.settings.theme == AppTheme::Light {
                                egui::Color32::from_rgb(255, 248, 225)
                            } else {
                                egui::Color32::from_rgb(68, 48, 29)
                            })
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("!").color(palette.warning));
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Duplicate trigger key{}: {names}",
                                            if duplicates.len() == 1 { "" } else { "s" }
                                        ))
                                        .color(palette.warning),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .link("Remove duplicates")
                                                .on_hover_text(
                                                    "Keep the first mapping for each trigger key",
                                                )
                                                .clicked()
                                            {
                                                self.remove_duplicates();
                                            }
                                        },
                                    );
                                });
                            });
                    }

                    ui.add_space(4.0);
                    let mapping_max_height = (ui.available_height() - 100.0).clamp(180.0, 420.0);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                        )
                        .max_height(mapping_max_height)
                        .show(ui, |ui| {
                            let row_width = ui.available_width();
                            let cell_gap = 6.0;
                            let cells_width = (row_width - cell_gap * 3.0 - 16.0).max(400.0);
                            let remove_width = (cells_width * 0.10).clamp(58.0, 82.0);
                            let modifiers_width = (cells_width - remove_width) * 0.34;
                            let key_width = (cells_width - remove_width - modifiers_width) / 2.0;
                            let table = egui::Grid::new("bindings_grid")
                                .striped(true)
                                .spacing(egui::vec2(cell_gap, 2.0))
                                .num_columns(4)
                                .show(ui, |ui| {
                                    ui.add_sized(
                                        [key_width, 22.0],
                                        egui::Label::new("When holding Space"),
                                    );
                                    ui.add_sized(
                                        [modifiers_width, 22.0],
                                        egui::Label::new("Modifiers"),
                                    );
                                    ui.add_sized([key_width, 22.0], egui::Label::new("Send key"));
                                    ui.add_sized([remove_width, 22.0], egui::Label::new(""));
                                    ui.end_row();

                                    for (index, binding) in
                                        self.settings.bindings.iter_mut().enumerate()
                                    {
                                        let input_active = self.capture_target
                                            == Some((index, BindingPart::Input));
                                        let output_active = self.capture_target
                                            == Some((index, BindingPart::Output));
                                        let is_duplicate = duplicate_keys.contains(&binding.input);
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(key_width, 26.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                let (capture_clicked, menu_open) = key_picker(
                                                    ui,
                                                    ("source_key", index),
                                                    &mut binding.input,
                                                    &self.choices,
                                                    true,
                                                    input_active,
                                                    is_duplicate,
                                                    key_width,
                                                    &palette,
                                                );
                                                if capture_clicked {
                                                    self.capture_target =
                                                        Some((index, BindingPart::Input));
                                                    ctx.request_repaint();
                                                }
                                                if menu_open {
                                                    self.capture_target = None;
                                                }
                                            },
                                        );

                                        ui.allocate_ui_with_layout(
                                            egui::vec2(modifiers_width, 26.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                let option_width = modifiers_width / 4.0;
                                                modifier_checkbox(
                                                    ui,
                                                    option_width,
                                                    &mut binding.modifiers.ctrl,
                                                    "Ctrl",
                                                );
                                                modifier_checkbox(
                                                    ui,
                                                    option_width,
                                                    &mut binding.modifiers.alt,
                                                    "Alt",
                                                );
                                                modifier_checkbox(
                                                    ui,
                                                    option_width,
                                                    &mut binding.modifiers.shift,
                                                    "Shift",
                                                );
                                                modifier_checkbox(
                                                    ui,
                                                    option_width,
                                                    &mut binding.modifiers.win,
                                                    "Win",
                                                );
                                            },
                                        );

                                        ui.allocate_ui_with_layout(
                                            egui::vec2(key_width, 26.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                let (capture_clicked, menu_open) = key_picker(
                                                    ui,
                                                    ("output_key", index),
                                                    &mut binding.output,
                                                    &self.choices,
                                                    false,
                                                    output_active,
                                                    false,
                                                    key_width,
                                                    &palette,
                                                );
                                                if capture_clicked {
                                                    self.capture_target =
                                                        Some((index, BindingPart::Output));
                                                    ctx.request_repaint();
                                                }
                                                if menu_open {
                                                    self.capture_target = None;
                                                }
                                            },
                                        );

                                        if ui
                                            .add_sized(
                                                [remove_width, 23.0],
                                                egui::Button::new("Remove"),
                                            )
                                            .clicked()
                                        {
                                            remove_row = Some(index);
                                        }
                                        ui.end_row();
                                    }
                                });
                            if self.scroll_to_bottom {
                                table.response.scroll_to_me(Some(egui::Align::BOTTOM));
                            }
                        });
                    self.scroll_to_bottom = false;
                    if let Some(index) = remove_row {
                        self.settings.bindings.remove(index);
                        if let Some((row, part)) = self.capture_target {
                            self.capture_target = match row.cmp(&index) {
                                std::cmp::Ordering::Less => Some((row, part)),
                                std::cmp::Ordering::Equal => None,
                                std::cmp::Ordering::Greater => Some((row - 1, part)),
                            };
                        }
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Add key").clicked() {
                            self.add_binding();
                        }
                        if ui.button("Reset defaults").clicked() {
                            self.settings = default_settings();
                            self.capture_target = None;
                            self.notice = "Default bindings restored. Save to apply them.".into();
                            self.is_error = false;
                        }
                        if ui.button("Quit program").clicked() {
                            exit_application();
                        }
                        if ui
                            .add_enabled(
                                self.update_receiver.is_none(),
                                egui::Button::new("Check for updates"),
                            )
                            .clicked()
                        {
                            self.check_for_updates();
                        }
                        let can_save = self.has_unsaved_changes() && duplicates.is_empty();
                        if ui
                            .add_enabled(can_save, egui::Button::new("Save changes"))
                            .clicked()
                        {
                            self.save();
                        }
                    });
                    ui.add_space(4.0);
                    let (status_color, status_text) = if self.has_unsaved_changes() {
                        (palette.warning, "Unsaved changes")
                    } else if self.is_error {
                        (palette.error, "Needs attention")
                    } else {
                        (palette.success, "Saved and applied")
                    };
                    ui.horizontal(|ui| {
                        draw_status_dot(ui, status_color);
                        ui.colored_label(status_color, status_text);
                    });
                    ui.label("Settings are stored in %APPDATA%\\RustSpace\\config.json.");
                    if let Some(status) = &self.update_status {
                        ui.colored_label(palette.muted, status);
                    }
                    if !self.notice.is_empty() {
                        let color = if self.is_error {
                            palette.error
                        } else {
                            palette.muted
                        };
                        ui.colored_label(color, &self.notice);
                    }
                });
        }

        fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            self.poll_update();
            if EXIT_REQUESTED.load(Ordering::Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn draw_status_dot(ui: &mut egui::Ui, color: egui::Color32) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.0, color);
    }

    fn check_and_start_update() -> Result<UpdateResult, String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(format!("RustSpace/{}", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|error| format!("Could not start the update check: {error}"))?;
        let release: GithubRelease = client
            .get(GITHUB_LATEST_RELEASE)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(|response| response.json())
            .map_err(|error| format!("Could not check GitHub releases: {error}"))?;

        let version_text = release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name);
        let latest_version = semver::Version::parse(version_text).map_err(|_| {
            format!(
                "GitHub release tag '{}' is not a valid version.",
                release.tag_name
            )
        })?;
        let current_version = semver::Version::parse(env!("CARGO_PKG_VERSION"))
            .expect("Cargo package version is valid semantic versioning");
        if latest_version <= current_version {
            return Ok(UpdateResult::UpToDate(latest_version.to_string()));
        }

        let installer_name = format!("RustSpace-Setup-v{latest_version}.exe");
        let expected_url = format!(
            "{GITHUB_RELEASE_DOWNLOAD_PREFIX}{}/{installer_name}",
            release.tag_name
        );
        let asset = release
            .assets
            .iter()
            .find(|asset| asset.name == installer_name)
            .ok_or_else(|| {
                format!(
                    "RustSpace {latest_version} is available, but its Windows installer is missing."
                )
            })?;
        if asset.browser_download_url != expected_url {
            return Err("GitHub returned an unexpected installer download URL.".into());
        }

        let checksum_name = format!("{installer_name}.sha256");
        let expected_checksum_url = format!(
            "{GITHUB_RELEASE_DOWNLOAD_PREFIX}{}/{checksum_name}",
            release.tag_name
        );
        let checksum_asset = release
            .assets
            .iter()
            .find(|asset| asset.name == checksum_name)
            .ok_or_else(|| {
                format!(
                    "RustSpace {latest_version} is available, but its SHA-256 checksum file is missing."
                )
            })?;
        if checksum_asset.browser_download_url != expected_checksum_url {
            return Err("GitHub returned an unexpected checksum download URL.".into());
        }

        let checksum_text = client
            .get(&checksum_asset.browser_download_url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::text)
            .map_err(|error| format!("Could not download the installer checksum: {error}"))?;
        let expected_hash = checksum_text
            .split_whitespace()
            .next()
            .map(|token| token.to_ascii_lowercase())
            .filter(|token| token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| "GitHub returned an invalid SHA-256 checksum file.".to_string())?;

        let response = client
            .get(&asset.browser_download_url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| format!("Could not download the RustSpace installer: {error}"))?;
        const MAX_INSTALLER_BYTES: u64 = 150 * 1024 * 1024;
        if response
            .content_length()
            .is_some_and(|length| length > MAX_INSTALLER_BYTES)
        {
            return Err("The RustSpace installer is larger than expected.".into());
        }
        let installer_bytes = response
            .bytes()
            .map_err(|error| format!("Could not read the RustSpace installer: {error}"))?;
        if installer_bytes.len() as u64 > MAX_INSTALLER_BYTES {
            return Err("The RustSpace installer is larger than expected.".into());
        }

        let actual_hash = crate::core_logic::sha256_hex(&installer_bytes);
        if actual_hash != expected_hash {
            return Err(
                "Downloaded installer failed SHA-256 checksum verification; update aborted.".into(),
            );
        }

        cleanup_old_temp_installers();
        let installer_path = std::env::temp_dir().join(format!(
            "RustSpace-Setup-v{latest_version}-{}.exe",
            std::process::id()
        ));
        std::fs::write(&installer_path, installer_bytes)
            .map_err(|error| format!("Could not save the RustSpace installer: {error}"))?;
        match Command::new(&installer_path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/NORESTART"])
            .spawn()
        {
            Ok(_) => Ok(UpdateResult::InstallerStarted(latest_version.to_string())),
            Err(error) => {
                let _ = std::fs::remove_file(&installer_path);
                Err(format!("Could not start the RustSpace installer: {error}"))
            }
        }
    }

    fn cleanup_old_temp_installers() {
        let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name.starts_with("RustSpace-Setup-v") && name.ends_with(".exe") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn modifier_checkbox(ui: &mut egui::Ui, width: f32, value: &mut bool, label: &str) {
        ui.allocate_ui_with_layout(
            egui::vec2(width, 26.0),
            egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Center),
            |ui| {
                ui.checkbox(value, label);
            },
        );
    }

    #[repr(C)]
    struct KbdLlHookStruct {
        vk_code: Dword,
        scan_code: Dword,
        flags: Dword,
        time: Dword,
        extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeyboardInput {
        vk: u16,
        scan: u16,
        flags: Dword,
        time: Dword,
        extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union InputData {
        keyboard: KeyboardInput,
        #[cfg(target_pointer_width = "64")]
        padding: [usize; 4],
        #[cfg(target_pointer_width = "32")]
        padding: [usize; 6],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        kind: Dword,
        data: InputData,
    }

    use crate::core_logic::{HookState, Modifiers as CoreModifiers, TapBinding};

    fn to_tap_binding(binding: Binding) -> TapBinding {
        TapBinding {
            output: binding.output,
            modifiers: CoreModifiers {
                ctrl: binding.modifiers.ctrl,
                alt: binding.modifiers.alt,
                shift: binding.modifiers.shift,
                win: binding.modifiers.win,
            },
        }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            callback: Option<unsafe extern "system" fn(i32, Wparam, Lparam) -> Lresult>,
            module: Hinstance,
            thread_id: Dword,
        ) -> Hhook;
        fn UnhookWindowsHookEx(hook: Hhook) -> Bool;
        fn CallNextHookEx(hook: Hhook, code: i32, w_param: Wparam, l_param: Lparam) -> Lresult;
        fn SendInput(count: Uint, inputs: *const Input, size: i32) -> Uint;
        fn MapVirtualKeyW(code: Uint, map_type: Uint) -> Uint;
        fn GetForegroundWindow() -> HWND;
        fn RegisterWindowMessageW(string: *const u16) -> Uint;
        fn SetTimer(hwnd: HWND, id_event: usize, elapse: Uint, timer_func: *const c_void) -> usize;
        fn KillTimer(hwnd: HWND, id_event: usize) -> Bool;
        fn EnumWindows(
            enum_func: unsafe extern "system" fn(HWND, LPARAM) -> Bool,
            l_param: LPARAM,
        ) -> Bool;
        fn GetWindowTextW(hwnd: HWND, string: *mut u16, max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: HWND, process_id: *mut Dword) -> Dword;
        fn MessageBoxW(
            window: *mut c_void,
            text: *const u16,
            caption: *const u16,
            kind: Uint,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Hinstance;
        fn OpenProcess(desired_access: Dword, inherit_handle: Bool, process_id: Dword) -> HANDLE;
        fn QueryFullProcessImageNameW(
            process: HANDLE,
            flags: Dword,
            exe_name: *mut u16,
            size: *mut Dword,
        ) -> Bool;
        fn MoveFileExW(
            existing_file_name: *const u16,
            new_file_name: *const u16,
            flags: Dword,
        ) -> Bool;
    }

    thread_local! {
        static HOOK_STATE: RefCell<HookState> = const { RefCell::new(HookState::new()) };
        static HOOK_HANDLE: Cell<Hhook> = const { Cell::new(null_mut()) };
        static TRAY_ICON_DATA: RefCell<Option<NOTIFYICONDATAW>> = const { RefCell::new(None) };
    }

    fn is_extended_key(vk: u32) -> bool {
        matches!(
            vk,
            VK_PRIOR
                | VK_NEXT
                | VK_END
                | VK_HOME
                | VK_LEFT
                | VK_UP
                | VK_RIGHT
                | VK_DOWN
                | VK_SNAPSHOT
                | VK_INSERT
                | VK_DELETE
                | 0x5b
                | 0x5c
                | 0x5d
                | 0x6f
                | 0x90
                | 0xa3
                | 0xa5
        )
    }

    fn keyboard_input(vk: u32, key_up: bool) -> Input {
        let mut flags = if key_up { KEYEVENTF_KEYUP } else { 0 };
        if is_extended_key(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let scan = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) as u16 };
        Input {
            kind: INPUT_KEYBOARD,
            data: InputData {
                keyboard: KeyboardInput {
                    vk: vk as u16,
                    scan,
                    flags,
                    time: 0,
                    extra_info: 0,
                },
            },
        }
    }

    const SEND_BATCH_SIZE: usize = 16;

    unsafe fn send_events(events: &[(u32, bool)]) {
        if events.is_empty() {
            return;
        }
        for chunk in events.chunks(SEND_BATCH_SIZE) {
            let mut inputs = [Input {
                kind: INPUT_KEYBOARD,
                data: InputData {
                    keyboard: KeyboardInput {
                        vk: 0,
                        scan: 0,
                        flags: 0,
                        time: 0,
                        extra_info: 0,
                    },
                },
            }; SEND_BATCH_SIZE];
            for (input, (vk, up)) in inputs.iter_mut().zip(chunk.iter()) {
                *input = keyboard_input(*vk, *up);
            }
            // SAFETY: `inputs` contains valid Win32 INPUT layouts for this call.
            unsafe {
                SendInput(
                    chunk.len() as Uint,
                    inputs.as_ptr(),
                    size_of::<Input>() as i32,
                );
            }
        }
    }

    fn release_all_held_keys() {
        let mut events = Vec::new();
        HOOK_STATE.with(|state| {
            state.borrow_mut().release_all(&mut events);
        });
        unsafe {
            send_events(&events);
        }
    }

    fn is_foreground_uipi_blocked() -> bool {
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_null() {
            // Secure desktop (UAC / Lock screen / Ctrl+Alt+Del)
            return true;
        }
        let mut pid: Dword = 0;
        unsafe {
            GetWindowThreadProcessId(fg, &mut pid);
        }
        if pid == 0 {
            return false;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
        }
        unsafe {
            CloseHandle(handle);
        }
        false
    }

    fn reconcile_stuck_keys() {
        let has_active = HOOK_STATE.with(|state| state.borrow().has_active_keys());
        if has_active && is_foreground_uipi_blocked() {
            release_all_held_keys();
        }
    }

    fn reinstall_keyboard_hook() {
        HOOK_HANDLE.with(|cell| {
            let old = cell.replace(null_mut());
            if !old.is_null() {
                unsafe {
                    UnhookWindowsHookEx(old);
                }
            }
            let new_hook = unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0)
            };
            cell.set(new_hook);
        });
    }

    unsafe extern "system" fn keyboard_hook(
        code: i32,
        w_param: Wparam,
        l_param: Lparam,
    ) -> Lresult {
        if code != HC_ACTION {
            return unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) };
        }

        // SAFETY: Windows supplies a KBDLLHOOKSTRUCT for HC_ACTION callbacks.
        let event = unsafe { &*(l_param as *const KbdLlHookStruct) };
        if event.flags & LLKHF_INJECTED != 0 || event.vk_code > 255 {
            return unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) };
        }

        let vk = event.vk_code;
        let down = matches!(w_param as Uint, WM_KEYDOWN | WM_SYSKEYDOWN);
        let up = matches!(w_param as Uint, WM_KEYUP | WM_SYSKEYUP);
        if !down && !up {
            return unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) };
        }

        let enabled = ENABLED.load(Ordering::Relaxed);
        let mut events = Vec::with_capacity(8);
        let swallow = HOOK_STATE.with(|state| {
            state.borrow_mut().handle_key(
                vk,
                down,
                enabled,
                |key| {
                    mapping_store()
                        .read()
                        .ok()
                        .and_then(|map| map.get(&key).copied())
                        .map(to_tap_binding)
                },
                &mut events,
            )
        });

        if !events.is_empty() {
            unsafe {
                send_events(&events);
            }
        }

        if swallow {
            1
        } else {
            unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) }
        }
    }

    fn show_main_window() {
        std::thread::spawn(|| match std::env::current_exe() {
            Ok(executable) => {
                if let Err(error) = Command::new(executable).arg("--ui").spawn() {
                    show_error(&format!("Could not open RustSpace settings: {error}"));
                }
            }
            Err(error) => show_error(&format!("Could not locate RustSpace.exe: {error}")),
        });
    }

    fn exit_application() {
        EXIT_REQUESTED.store(true, Ordering::Relaxed);
        let hwnd = tray_window();
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, AGENT_QUIT_MESSAGE, 0, 0);
            }
        }
        if let Some(context) = GUI_CONTEXT.get() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    unsafe fn show_tray_menu(hwnd: HWND) {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let show: Vec<u16> = "Open RustSpace\0".encode_utf16().collect();
        let quit: Vec<u16> = "Exit\0".encode_utf16().collect();
        unsafe {
            AppendMenuW(menu, MF_STRING, MENU_SHOW as usize, show.as_ptr());
            AppendMenuW(menu, MF_STRING, MENU_EXIT as usize, quit.as_ptr());
        }
        let mut point = POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
        }
        let command = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            )
        };
        unsafe {
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
        match command {
            MENU_SHOW => show_main_window(),
            MENU_EXIT => exit_application(),
            _ => {}
        }
    }

    struct UiWindowSearch {
        expected_exe_lower: String,
        self_pid: Dword,
        found: HWND,
    }

    fn process_exe_lower(pid: Dword) -> Option<String> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as Dword;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) };
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 || len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase())
    }

    unsafe extern "system" fn enum_ui_window_proc(hwnd: HWND, l_param: LPARAM) -> Bool {
        let search = unsafe { &mut *(l_param as *mut UiWindowSearch) };
        let mut title_buf = [0u16; 128];
        let len = unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
        if len <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&title_buf[..len as usize]);
        if title != SETTINGS_WINDOW_TITLE {
            return 1;
        }
        let mut pid: Dword = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid == 0 || pid == search.self_pid {
            return 1;
        }
        if process_exe_lower(pid).as_deref() == Some(search.expected_exe_lower.as_str()) {
            search.found = hwnd;
            return 0;
        }
        1
    }

    fn find_rustspace_ui_window() -> HWND {
        let Ok(exe) = std::env::current_exe() else {
            return null_mut();
        };
        let mut search = UiWindowSearch {
            expected_exe_lower: exe.to_string_lossy().to_ascii_lowercase(),
            self_pid: std::process::id(),
            found: null_mut(),
        };
        unsafe {
            EnumWindows(
                enum_ui_window_proc,
                (&mut search as *mut UiWindowSearch) as LPARAM,
            );
        }
        search.found
    }

    fn request_agent_exit() {
        EXIT_REQUESTED.store(true, Ordering::Relaxed);
        let ui = find_rustspace_ui_window();
        if !ui.is_null() {
            unsafe {
                PostMessageW(ui, WM_CLOSE, 0, 0);
            }
        }
        unsafe {
            PostQuitMessage(0);
        }
    }

    unsafe extern "system" fn tray_window_proc(
        hwnd: HWND,
        message: u32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        let taskbar_created = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
        if taskbar_created != 0 && message == taskbar_created {
            TRAY_ICON_DATA.with(|slot| {
                if let Some(data) = slot.borrow().as_ref() {
                    unsafe {
                        Shell_NotifyIconW(NIM_ADD, data);
                        Shell_NotifyIconW(NIM_SETVERSION, data);
                    }
                }
            });
            return 0;
        }
        if message == WM_TIMER && w_param == RECONCILE_TIMER_ID {
            reconcile_stuck_keys();
            return 0;
        }
        if message == WM_POWERBROADCAST
            && matches!(w_param, PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC)
        {
            release_all_held_keys();
            reinstall_keyboard_hook();
            return 1;
        }
        if message == WM_COPYDATA {
            if l_param == 0 {
                return 0;
            }
            let data = unsafe { &*(l_param as *const CopyDataStruct) };
            if data.dw_data != APPLY_SETTINGS_COPYDATA
                || data.lp_data.is_null()
                || data.cb_data == 0
                || data.cb_data > 65_536
            {
                return 0;
            }
            let bytes = unsafe {
                std::slice::from_raw_parts(data.lp_data.cast::<u8>(), data.cb_data as usize)
            };
            if let Ok(settings) = serde_json::from_slice::<Settings>(bytes) {
                release_all_held_keys();
                apply_settings(&settings);
                return 1;
            }
            return 0;
        }
        if message == AGENT_QUIT_MESSAGE {
            request_agent_exit();
            return 0;
        }
        if message == WM_CLOSE {
            request_agent_exit();
            return 0;
        }
        if message == SET_ENABLED_MESSAGE {
            let enabled = w_param != 0;
            if !enabled {
                release_all_held_keys();
            }
            ENABLED.store(enabled, Ordering::Relaxed);
            return 1;
        }
        if message == TRAY_MESSAGE {
            match l_param as u32 & 0xffff {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT => show_main_window(),
                WM_RBUTTONUP | WM_CONTEXTMENU => unsafe { show_tray_menu(hwnd) },
                _ => {}
            }
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, message, w_param, l_param) }
    }

    struct TrayHost {
        hwnd: HWND,
        data: NOTIFYICONDATAW,
        icon: HICON,
    }

    impl TrayHost {
        fn install() -> Result<Self, String> {
            let taskbar_msg: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
            let msg_id = unsafe { RegisterWindowMessageW(taskbar_msg.as_ptr()) };
            TASKBAR_CREATED_MSG.store(msg_id, Ordering::Relaxed);

            let class_name: Vec<u16> = "RustSpaceTrayHost\0".encode_utf16().collect();
            let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
            let window_class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(tray_window_proc),
                lpszClassName: class_name.as_ptr(),
                ..Default::default()
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Could not register the notification-area window.".into());
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    class_name.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    instance,
                    std::ptr::null(),
                )
            };
            if hwnd.is_null() {
                return Err("Could not create the notification-area window.".into());
            }

            let mut data = NOTIFYICONDATAW::default();
            data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            data.uID = 1;
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = TRAY_MESSAGE;
            let icon_png = include_bytes!("../assets/rustspace.png");
            let icon = unsafe {
                CreateIconFromResourceEx(
                    icon_png.as_ptr() as *mut u8,
                    icon_png.len() as u32,
                    1,
                    0x0003_0000,
                    0,
                    0,
                    LR_DEFAULTCOLOR,
                )
            };
            if icon.is_null() {
                unsafe {
                    DestroyWindow(hwnd);
                }
                return Err("Could not load the RustSpace notification icon.".into());
            }
            data.hIcon = icon;
            let tooltip: Vec<u16> = "RustSpace\0".encode_utf16().collect();
            data.szTip[..tooltip.len()].copy_from_slice(&tooltip);
            if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } == 0 {
                unsafe {
                    DestroyWindow(hwnd);
                    DestroyIcon(icon);
                }
                return Err("Could not add the RustSpace notification icon.".into());
            }
            unsafe {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &data);
                SetTimer(
                    hwnd,
                    RECONCILE_TIMER_ID,
                    RECONCILE_INTERVAL_MS,
                    std::ptr::null(),
                );
            }
            TRAY_ICON_DATA.with(|slot| *slot.borrow_mut() = Some(data));
            Ok(Self { hwnd, data, icon })
        }
    }

    impl Drop for TrayHost {
        fn drop(&mut self) {
            TRAY_ICON_DATA.with(|slot| *slot.borrow_mut() = None);
            unsafe {
                KillTimer(self.hwnd, RECONCILE_TIMER_ID);
                Shell_NotifyIconW(NIM_DELETE, &self.data);
                DestroyWindow(self.hwnd);
                DestroyIcon(self.icon);
            }
        }
    }

    struct HookGuard;

    struct InstanceMutex(HANDLE);

    impl InstanceMutex {
        fn acquire(name: &str) -> Result<Option<Self>, String> {
            let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
            if handle.is_null() {
                return Err("Could not enforce the single-instance setting.".into());
            }
            // Read the result immediately after CreateMutexW so another API call cannot replace it.
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(handle);
                }
                return Ok(None);
            }
            Ok(Some(Self(handle)))
        }
    }

    impl Drop for InstanceMutex {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    impl Drop for HookGuard {
        fn drop(&mut self) {
            release_all_held_keys();
            HOOK_HANDLE.with(|cell| {
                let hook = cell.replace(null_mut());
                if !hook.is_null() {
                    unsafe {
                        UnhookWindowsHookEx(hook);
                    }
                }
            });
        }
    }

    pub fn run() -> Result<(), String> {
        let app_user_model_id: Vec<u16> = "CutByPham.RustSpace\0".encode_utf16().collect();
        // SAFETY: the app ID is a stable, null-terminated UTF-16 string.
        unsafe {
            SetCurrentProcessExplicitAppUserModelID(app_user_model_id.as_ptr());
        }
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.iter().any(|arg| arg == "--ui") {
            return run_settings_ui();
        }
        if args.iter().any(|arg| arg == "--background") {
            let Some(mutex) = InstanceMutex::acquire(AGENT_MUTEX_NAME)? else {
                return Ok(());
            };
            return run_agent(mutex, false);
        }

        match InstanceMutex::acquire(AGENT_MUTEX_NAME)? {
            Some(mutex) => run_agent(mutex, true),
            None => {
                show_main_window();
                Ok(())
            }
        }
    }

    fn run_agent(_instance_mutex: InstanceMutex, show_settings: bool) -> Result<(), String> {
        let (settings, _) = load_settings();
        if let Ok(exe) = std::env::current_exe() {
            if !is_dev_build_exe(&exe) {
                let _ = set_start_with_windows(settings.start_with_windows);
            }
        }
        apply_settings(&settings);
        let _tray_host = TrayHost::install()?;

        // SAFETY: the hook belongs to this UI thread, whose event loop pumps messages.
        let hook = unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0)
        };
        if hook.is_null() {
            return Err("Could not install the low-level keyboard hook.".into());
        }
        HOOK_HANDLE.with(|cell| cell.set(hook));
        let _hook_guard = HookGuard;

        if show_settings {
            show_main_window();
        }

        let mut message = MSG::default();
        loop {
            let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
            if result == 0 {
                break;
            }
            if result == -1 {
                return Err("The RustSpace background message loop failed.".into());
            }
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    }

    fn run_settings_ui() -> Result<(), String> {
        let _ui_mutex = match InstanceMutex::acquire(UI_MUTEX_NAME)? {
            Some(mutex) => mutex,
            None => {
                activate_existing_settings_window();
                return Ok(());
            }
        };
        let (saved_settings, notice) = load_settings();
        let settings = load_draft()
            .filter(|draft| *draft != saved_settings)
            .unwrap_or_else(|| saved_settings.clone());
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([700.0, 620.0])
                .with_resizable(false)
                .with_icon(Arc::new(
                    eframe::icon_data::from_png_bytes(include_bytes!("../assets/rustspace.png"))
                        .expect("embedded RustSpace icon is valid PNG"),
                ))
                .with_visible(true),
            ..Default::default()
        };
        eframe::run_native(
            "RustSpace",
            options,
            Box::new(move |creation_context| {
                let _ = GUI_CONTEXT.set(creation_context.egui_ctx.clone());
                Ok(Box::new(RustSpaceApp::new(
                    settings,
                    saved_settings,
                    notice,
                )))
            }),
        )
        .map_err(|error| format!("Could not open RustSpace settings: {error}"))
    }

    fn activate_existing_settings_window() {
        for _ in 0..20 {
            let hwnd = find_rustspace_ui_window();
            if !hwnd.is_null() {
                unsafe {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn show_error(error: &str) {
        let text: Vec<u16> = error.encode_utf16().chain(Some(0)).collect();
        let caption: Vec<u16> = "RustSpace".encode_utf16().chain(Some(0)).collect();
        // SAFETY: both strings are null-terminated UTF-16 buffers for this call.
        unsafe {
            MessageBoxW(null_mut(), text.as_ptr(), caption.as_ptr(), 0x10);
        }
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = windows_app::run() {
        windows_app::show_error(&error);
        std::process::exit(1);
    }
}

#[cfg(any(windows, test))]
mod core_logic {
    pub const VK_SPACE: u32 = 0x20;
    const VK_SHIFT: u32 = 0x10;
    const VK_CONTROL: u32 = 0x11;
    const VK_MENU: u32 = 0x12;
    const VK_LWIN: u32 = 0x5b;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Modifiers {
        pub ctrl: bool,
        pub alt: bool,
        pub shift: bool,
        pub win: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TapBinding {
        pub output: u32,
        pub modifiers: Modifiers,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct HeldOutput {
        output: u32,
        modifiers: Modifiers,
    }

    pub fn is_modifier_key(vk: u32) -> bool {
        matches!(vk, 0x10 | 0x11 | 0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
    }

    pub struct HookState {
        space_held: bool,
        space_used: bool,
        space_blocked: bool,
        held_outputs: [Option<HeldOutput>; 256],
        synthetic_mod_counts: [u16; 4], // [ctrl, alt, shift, win]
        physical_mod_vks: [bool; 256],
    }

    impl HookState {
        pub const fn new() -> Self {
            Self {
                space_held: false,
                space_used: false,
                space_blocked: false,
                held_outputs: [None; 256],
                synthetic_mod_counts: [0; 4],
                physical_mod_vks: [false; 256],
            }
        }

        pub fn has_active_keys(&self) -> bool {
            self.space_held || self.held_outputs.iter().any(Option::is_some)
        }

        fn is_physical_mod_held(&self, mod_idx: usize) -> bool {
            match mod_idx {
                0 => {
                    self.physical_mod_vks[0x11]
                        || self.physical_mod_vks[0xa2]
                        || self.physical_mod_vks[0xa3]
                }
                1 => {
                    self.physical_mod_vks[0x12]
                        || self.physical_mod_vks[0xa4]
                        || self.physical_mod_vks[0xa5]
                }
                2 => {
                    self.physical_mod_vks[0x10]
                        || self.physical_mod_vks[0xa0]
                        || self.physical_mod_vks[0xa1]
                }
                3 => self.physical_mod_vks[0x5b] || self.physical_mod_vks[0x5c],
                _ => false,
            }
        }

        fn emit_chord_down(&mut self, binding: TapBinding, out: &mut Vec<(u32, bool)>) {
            let mods = [
                (binding.modifiers.ctrl, 0usize, VK_CONTROL),
                (binding.modifiers.alt, 1usize, VK_MENU),
                (binding.modifiers.shift, 2usize, VK_SHIFT),
                (binding.modifiers.win, 3usize, VK_LWIN),
            ];
            for (want, idx, vk) in mods {
                if want {
                    self.synthetic_mod_counts[idx] =
                        self.synthetic_mod_counts[idx].saturating_add(1);
                    if self.synthetic_mod_counts[idx] == 1 && !self.is_physical_mod_held(idx) {
                        out.push((vk, false));
                    }
                }
            }
            out.push((binding.output, false));
        }

        fn emit_chord_up(&mut self, held: HeldOutput, out: &mut Vec<(u32, bool)>) {
            out.push((held.output, true));
            let mods = [
                (held.modifiers.win, 3usize, VK_LWIN),
                (held.modifiers.shift, 2usize, VK_SHIFT),
                (held.modifiers.alt, 1usize, VK_MENU),
                (held.modifiers.ctrl, 0usize, VK_CONTROL),
            ];
            for (want, idx, vk) in mods {
                if want {
                    self.synthetic_mod_counts[idx] =
                        self.synthetic_mod_counts[idx].saturating_sub(1);
                    if self.synthetic_mod_counts[idx] == 0 && !self.is_physical_mod_held(idx) {
                        out.push((vk, true));
                    }
                }
            }
        }

        /// Processes a physical key event. Returns `true` if the hook should swallow the event.
        pub fn handle_key<F>(
            &mut self,
            vk: u32,
            down: bool,
            enabled: bool,
            lookup: F,
            out: &mut Vec<(u32, bool)>,
        ) -> bool
        where
            F: FnOnce(u32) -> Option<TapBinding>,
        {
            if vk > 255 {
                return false;
            }
            let index = vk as usize;
            if is_modifier_key(vk) {
                self.physical_mod_vks[index] = down;
            }

            if vk == VK_SPACE {
                if down {
                    let new_press = !self.space_held;
                    if !enabled && new_press {
                        return false;
                    }
                    if new_press {
                        self.space_used = false;
                        self.space_blocked = false;
                    }
                    self.space_held = true;
                } else {
                    if !self.space_held {
                        return false;
                    }
                    if self.space_blocked {
                        out.push((VK_SPACE, true));
                    } else if !self.space_used {
                        out.push((VK_SPACE, false));
                        out.push((VK_SPACE, true));
                    }
                    self.space_held = false;
                    self.space_used = false;
                    self.space_blocked = false;
                }
                return true;
            }

            // Always release previously remapped keys on key-up even if `space_blocked` is true.
            if !down {
                if let Some(held) = self.held_outputs[index].take() {
                    self.emit_chord_up(held, out);
                    return true;
                }
                return false;
            }

            if self.space_blocked {
                return false;
            }

            if let Some(prior) = self.held_outputs[index] {
                out.push((prior.output, false));
                return true;
            }

            if self.space_held {
                let binding = if enabled { lookup(vk) } else { None };
                if let Some(binding) = binding {
                    self.space_used = true;
                    self.held_outputs[index] = Some(HeldOutput {
                        output: binding.output,
                        modifiers: binding.modifiers,
                    });
                    self.emit_chord_down(binding, out);
                    return true;
                } else if !is_modifier_key(vk) && !self.space_used {
                    self.space_used = true;
                    self.space_blocked = true;
                    out.push((VK_SPACE, false));
                    out.push((vk, false));
                    return true;
                }
            }

            false
        }

        pub fn release_all(&mut self, out: &mut Vec<(u32, bool)>) {
            for index in 0..256 {
                if let Some(held) = self.held_outputs[index].take() {
                    self.emit_chord_up(held, out);
                }
            }
            if self.space_held {
                if self.space_blocked {
                    out.push((VK_SPACE, true));
                } else if !self.space_used {
                    out.push((VK_SPACE, false));
                    out.push((VK_SPACE, true));
                }
            }
            self.space_held = false;
            self.space_used = false;
            self.space_blocked = false;
            self.synthetic_mod_counts = [0; 4];
            self.physical_mod_vks = [false; 256];
        }

        #[cfg(test)]
        pub fn reconcile_stuck_keys<F>(&mut self, is_down: F, out: &mut Vec<(u32, bool)>)
        where
            F: Fn(u32) -> bool,
        {
            for vk in [
                0x10u32, 0x11, 0x12, 0x5b, 0x5c, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5,
            ] {
                if self.physical_mod_vks[vk as usize] && !is_down(vk) {
                    self.physical_mod_vks[vk as usize] = false;
                }
            }
            for index in 0..256 {
                if self.held_outputs[index].is_some() && !is_down(index as u32) {
                    if let Some(held) = self.held_outputs[index].take() {
                        self.emit_chord_up(held, out);
                    }
                }
            }
            if self.space_held && !is_down(VK_SPACE) {
                if self.space_blocked {
                    out.push((VK_SPACE, true));
                }
                self.space_held = false;
                self.space_used = false;
                self.space_blocked = false;
            }
        }
    }

    pub fn sha256_hex(data: &[u8]) -> String {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let bit_len = (data.len() as u64).wrapping_mul(8);
        let mut padded = Vec::with_capacity(data.len() + 72);
        padded.extend_from_slice(data);
        padded.push(0x80);
        while padded.len() % 64 != 56 {
            padded.push(0);
        }
        padded.extend_from_slice(&bit_len.to_be_bytes());

        for chunk in padded.chunks_exact(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = hh
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);

                hh = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            let vals = [a, b, c, d, e, f, g, hh];
            for (slot, val) in h.iter_mut().zip(vals) {
                *slot = slot.wrapping_add(val);
            }
        }

        let mut out = String::with_capacity(64);
        for word in h {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::core_logic::{HookState, Modifiers, TapBinding, VK_SPACE, sha256_hex};

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn tap_space_sends_space_on_release() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        assert!(state.handle_key(VK_SPACE, true, true, |_| None, &mut out));
        assert!(out.is_empty());
        assert!(state.handle_key(VK_SPACE, false, true, |_| None, &mut out));
        assert_eq!(out, vec![(VK_SPACE, false), (VK_SPACE, true)]);
    }

    #[test]
    fn overlapping_chords_keep_shared_modifiers_held() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let win_ctrl = Modifiers {
            ctrl: true,
            win: true,
            ..Modifiers::default()
        };
        let lookup = |vk| match vk {
            0x41 => Some(TapBinding {
                output: 0x31,
                modifiers: win_ctrl,
            }),
            0x53 => Some(TapBinding {
                output: 0x32,
                modifiers: win_ctrl,
            }),
            _ => None,
        };
        state.handle_key(VK_SPACE, true, true, lookup, &mut out);
        state.handle_key(0x41, true, true, lookup, &mut out);
        assert_eq!(out, vec![(0x11, false), (0x5b, false), (0x31, false)]);
        out.clear();

        // Press S while A is still held: should NOT re-press Ctrl/Win
        state.handle_key(0x53, true, true, lookup, &mut out);
        assert_eq!(out, vec![(0x32, false)]);
        out.clear();

        // Release A while S is still held: should NOT release Ctrl/Win yet
        state.handle_key(0x41, false, true, lookup, &mut out);
        assert_eq!(out, vec![(0x31, true)]);
        out.clear();

        // Release S: now Ctrl/Win should release
        state.handle_key(0x53, false, true, lookup, &mut out);
        assert_eq!(out, vec![(0x32, true), (0x5b, true), (0x11, true)]);
    }

    #[test]
    fn held_output_releases_even_when_space_blocked() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let left = TapBinding {
            output: 0x25,
            modifiers: Modifiers::default(),
        };
        // Hold Space + H, release Space while holding H
        state.handle_key(VK_SPACE, true, true, |_| Some(left), &mut out);
        state.handle_key(0x48, true, true, |_| Some(left), &mut out);
        state.handle_key(VK_SPACE, false, true, |_| Some(left), &mut out);
        out.clear();

        // Press Space + unmapped T -> sets space_blocked = true
        state.handle_key(VK_SPACE, true, true, |_| None, &mut out);
        state.handle_key(0x54, true, true, |_| None, &mut out);
        out.clear();

        // Releasing H must still send Left key-up!
        assert!(state.handle_key(0x48, false, true, |_| None, &mut out));
        assert_eq!(out, vec![(0x25, true)]);
    }

    #[test]
    fn reconcile_clears_stuck_keys_after_missed_keyup() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let binding = TapBinding {
            output: 0x25,
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
        };
        state.handle_key(VK_SPACE, true, true, |_| Some(binding), &mut out);
        state.handle_key(0x48, true, true, |_| Some(binding), &mut out);
        out.clear();

        // Simulate elevated window / lock screen eating all key-ups
        state.reconcile_stuck_keys(|_| false, &mut out);
        assert_eq!(out, vec![(0x25, true), (0x11, true)]);
        assert!(!state.has_active_keys());
    }
}
