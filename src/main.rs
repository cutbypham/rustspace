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
    const INPUT_MOUSE: Dword = 0;
    const INPUT_KEYBOARD: Dword = 1;
    const KEYEVENTF_EXTENDEDKEY: Dword = 0x0001;
    const KEYEVENTF_KEYUP: Dword = 0x0002;
    const MOUSEEVENTF_LEFTDOWN: Dword = 0x0002;
    const MOUSEEVENTF_LEFTUP: Dword = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: Dword = 0x0008;
    const MOUSEEVENTF_RIGHTUP: Dword = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: Dword = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: Dword = 0x0040;
    const MOUSEEVENTF_XDOWN: Dword = 0x0080;
    const MOUSEEVENTF_XUP: Dword = 0x0100;
    const XBUTTON1: Dword = 0x0001;
    const XBUTTON2: Dword = 0x0002;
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

    const VK_LBUTTON: u32 = 0x01;
    const VK_RBUTTON: u32 = 0x02;
    const VK_MBUTTON: u32 = 0x04;
    const VK_XBUTTON1: u32 = 0x05;
    const VK_XBUTTON2: u32 = 0x06;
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
        #[serde(default)]
        disabled_apps: Vec<String>,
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
            disabled_apps: Vec::new(),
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
        for (vk, label) in [
            (VK_LBUTTON, "Left Click"),
            (VK_RBUTTON, "Right Click"),
            (VK_MBUTTON, "Middle Click"),
            (VK_XBUTTON1, "Mouse Back"),
            (VK_XBUTTON2, "Mouse Forward"),
        ] {
            keys.push(KeyChoice {
                vk,
                label: label.to_string(),
            });
        }
        keys
    }

    fn is_mouse_button_vk(vk: u32) -> bool {
        matches!(
            vk,
            VK_LBUTTON | VK_RBUTTON | VK_MBUTTON | VK_XBUTTON1 | VK_XBUTTON2
        )
    }

    fn short_key_label(keys: &[KeyChoice], vk: u32) -> String {
        match vk {
            VK_LEFT => "←".into(),
            VK_RIGHT => "→".into(),
            VK_UP => "↑".into(),
            VK_DOWN => "↓".into(),
            VK_BACK => "Bksp".into(),
            VK_DELETE => "Del".into(),
            VK_INSERT => "Ins".into(),
            VK_HOME => "Hm".into(),
            VK_END => "End".into(),
            VK_PRIOR => "PgU".into(),
            VK_NEXT => "PgD".into(),
            VK_RETURN => "↵".into(),
            VK_TAB => "Tab".into(),
            VK_ESCAPE => "Esc".into(),
            VK_SPACE => "Spc".into(),
            VK_SNAPSHOT => "Prt".into(),
            VK_LBUTTON => "LMB".into(),
            VK_RBUTTON => "RMB".into(),
            VK_MBUTTON => "MMB".into(),
            VK_XBUTTON1 => "M4".into(),
            VK_XBUTTON2 => "M5".into(),
            _ => key_label(keys, vk),
        }
    }

    fn short_binding_legend(keys: &[KeyChoice], binding: &Binding) -> String {
        let mut s = String::new();
        if binding.modifiers.ctrl {
            s.push('^');
        }
        if binding.modifiers.alt {
            s.push('!');
        }
        if binding.modifiers.shift {
            s.push('+');
        }
        if binding.modifiers.win {
            s.push('W');
        }
        s.push_str(&short_key_label(keys, binding.output));
        s
    }

    fn format_binding_summary(keys: &[KeyChoice], binding: &Binding) -> String {
        let mut parts = Vec::new();
        if binding.modifiers.ctrl {
            parts.push("Ctrl".to_string());
        }
        if binding.modifiers.alt {
            parts.push("Alt".to_string());
        }
        if binding.modifiers.shift {
            parts.push("Shift".to_string());
        }
        if binding.modifiers.win {
            parts.push("Win".to_string());
        }
        parts.push(key_label(keys, binding.output));
        format!(
            "Space + {} -> {}",
            key_label(keys, binding.input),
            parts.join("+")
        )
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

    struct UiPalette {
        bg: egui::Color32,
        surface: egui::Color32,
        subtle: egui::Color32,
        border: egui::Color32,
        text: egui::Color32,
        muted: egui::Color32,
        accent: egui::Color32,
        accent_fg: egui::Color32,
        ring: egui::Color32,
        ring_soft: egui::Color32,
        kb_mapped: egui::Color32,
        kb_mapped_border: egui::Color32,
        kb_mapped_text: egui::Color32,
        kb_space: egui::Color32,
        kb_space_fg: egui::Color32,
        success: egui::Color32,
        warning: egui::Color32,
        error: egui::Color32,
    }

    fn ui_palette(theme: AppTheme) -> UiPalette {
        let rgb = egui::Color32::from_rgb;
        match theme {
            AppTheme::Light => UiPalette {
                bg: rgb(250, 250, 250),
                surface: rgb(255, 255, 255),
                subtle: rgb(241, 242, 245),
                border: rgb(228, 230, 235),
                text: rgb(22, 24, 29),
                muted: rgb(107, 114, 128),
                accent: rgb(24, 24, 27),
                accent_fg: rgb(255, 255, 255),
                ring: rgb(37, 99, 235),
                ring_soft: rgb(232, 240, 254),
                kb_mapped: rgb(232, 240, 254),
                kb_mapped_border: rgb(147, 180, 245),
                kb_mapped_text: rgb(29, 78, 216),
                kb_space: rgb(24, 24, 27),
                kb_space_fg: rgb(255, 255, 255),
                success: rgb(22, 163, 74),
                warning: rgb(180, 83, 9),
                error: rgb(220, 38, 38),
            },
            AppTheme::Dark => UiPalette {
                bg: rgb(17, 18, 21),
                surface: rgb(24, 26, 31),
                subtle: rgb(34, 37, 44),
                border: rgb(44, 48, 56),
                text: rgb(243, 244, 246),
                muted: rgb(156, 163, 175),
                accent: rgb(243, 244, 246),
                accent_fg: rgb(17, 18, 21),
                ring: rgb(96, 165, 250),
                ring_soft: rgb(29, 41, 61),
                kb_mapped: rgb(27, 40, 64),
                kb_mapped_border: rgb(59, 102, 176),
                kb_mapped_text: rgb(147, 197, 253),
                kb_space: rgb(229, 231, 235),
                kb_space_fg: rgb(17, 18, 21),
                success: rgb(74, 222, 128),
                warning: rgb(251, 191, 36),
                error: rgb(248, 113, 113),
            },
        }
    }

    fn apply_theme(ctx: &egui::Context, theme: AppTheme) {
        let egui_theme = match theme {
            AppTheme::Light => egui::Theme::Light,
            AppTheme::Dark => egui::Theme::Dark,
        };
        let palette = ui_palette(theme);
        let mut style = ctx.style_of(egui_theme).as_ref().clone();
        style.visuals.panel_fill = palette.bg;
        style.visuals.window_fill = palette.surface;
        style.visuals.extreme_bg_color = palette.subtle;
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.interact_size = egui::vec2(34.0, 22.0);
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
                && !is_mouse_button_vk(binding.input)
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
                && !is_mouse_button_vk(binding.input)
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

    fn disabled_apps_store() -> &'static RwLock<Vec<String>> {
        static APPS: OnceLock<RwLock<Vec<String>>> = OnceLock::new();
        APPS.get_or_init(|| RwLock::new(Vec::new()))
    }

    static ENABLED: AtomicBool = AtomicBool::new(true);
    static HAS_DISABLED_APPS: AtomicBool = AtomicBool::new(false);
    static LAST_FG_HWND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static LAST_FG_DISABLED: AtomicBool = AtomicBool::new(false);

    fn apply_settings(settings: &Settings) {
        if let Ok(mut map) = mapping_store().write() {
            map.clear();
            for binding in &settings.bindings {
                map.entry(binding.input).or_insert(*binding);
            }
        }
        let normalized: Vec<String> = settings
            .disabled_apps
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        HAS_DISABLED_APPS.store(!normalized.is_empty(), Ordering::Relaxed);
        if let Ok(mut apps) = disabled_apps_store().write() {
            *apps = normalized;
        }
        // Invalidate foreground window cache so updated rules apply immediately.
        LAST_FG_HWND.store(0, Ordering::Relaxed);
        LAST_FG_DISABLED.store(false, Ordering::Relaxed);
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
        selected_key: Option<u32>,
        capturing: bool,
        picker_open: bool,
        picker_search: String,
        apps_open: bool,
        app_input: String,
        open_windows: Vec<(String, String)>,
        update_receiver: Option<Receiver<Result<UpdateResult, String>>>,
        update_status: Option<String>,
    }

    const QWERTY_ROWS: &[&[(&str, Option<u32>, f32)]] = &[
        &[
            ("Esc", Some(VK_ESCAPE), 1.15),
            ("F1", Some(0x70), 1.0),
            ("F2", Some(0x71), 1.0),
            ("F3", Some(0x72), 1.0),
            ("F4", Some(0x73), 1.0),
            ("F5", Some(0x74), 1.0),
            ("F6", Some(0x75), 1.0),
            ("F7", Some(0x76), 1.0),
            ("F8", Some(0x77), 1.0),
            ("F9", Some(0x78), 1.0),
            ("F10", Some(0x79), 1.0),
            ("F11", Some(0x7a), 1.0),
            ("F12", Some(0x7b), 1.0),
            ("PgU", Some(VK_PRIOR), 1.1),
            ("PgD", Some(VK_NEXT), 1.1),
        ],
        &[
            ("`", Some(0xc0), 1.0),
            ("1", Some(0x31), 1.0),
            ("2", Some(0x32), 1.0),
            ("3", Some(0x33), 1.0),
            ("4", Some(0x34), 1.0),
            ("5", Some(0x35), 1.0),
            ("6", Some(0x36), 1.0),
            ("7", Some(0x37), 1.0),
            ("8", Some(0x38), 1.0),
            ("9", Some(0x39), 1.0),
            ("0", Some(0x30), 1.0),
            ("-", Some(0xbd), 1.0),
            ("=", Some(0xbb), 1.0),
            ("Bksp", Some(VK_BACK), 1.8),
            ("Ins", Some(VK_INSERT), 1.2),
        ],
        &[
            ("Tab", Some(VK_TAB), 1.4),
            ("Q", Some(0x51), 1.0),
            ("W", Some(0x57), 1.0),
            ("E", Some(0x45), 1.0),
            ("R", Some(0x52), 1.0),
            ("T", Some(0x54), 1.0),
            ("Y", Some(0x59), 1.0),
            ("U", Some(0x55), 1.0),
            ("I", Some(0x49), 1.0),
            ("O", Some(0x4f), 1.0),
            ("P", Some(0x50), 1.0),
            ("[", Some(0xdb), 1.0),
            ("]", Some(0xdd), 1.0),
            ("\\", Some(0xdc), 1.4),
            ("Del", Some(VK_DELETE), 1.2),
        ],
        &[
            ("Caps", None, 1.7),
            ("A", Some(0x41), 1.0),
            ("S", Some(0x53), 1.0),
            ("D", Some(0x44), 1.0),
            ("F", Some(0x46), 1.0),
            ("G", Some(0x47), 1.0),
            ("H", Some(0x48), 1.0),
            ("J", Some(0x4a), 1.0),
            ("K", Some(0x4b), 1.0),
            ("L", Some(0x4c), 1.0),
            (";", Some(0xba), 1.0),
            ("'", Some(0xde), 1.0),
            ("Enter", Some(VK_RETURN), 2.1),
            ("Hom", Some(VK_HOME), 1.2),
        ],
        &[
            ("Shift", None, 2.2),
            ("Z", Some(0x5a), 1.0),
            ("X", Some(0x58), 1.0),
            ("C", Some(0x43), 1.0),
            ("V", Some(0x56), 1.0),
            ("B", Some(0x42), 1.0),
            ("N", Some(0x4e), 1.0),
            ("M", Some(0x4d), 1.0),
            (",", Some(0xbc), 1.0),
            (".", Some(0xbe), 1.0),
            ("/", Some(0xbf), 1.0),
            ("↑", Some(VK_UP), 1.2),
            ("End", Some(VK_END), 1.2),
        ],
        &[
            ("Ctrl", None, 1.3),
            ("Win", None, 1.1),
            ("Alt", None, 1.1),
            ("SPACE", Some(VK_SPACE), 6.5),
            ("Alt", None, 1.1),
            ("←", Some(VK_LEFT), 1.1),
            ("↓", Some(VK_DOWN), 1.1),
            ("→", Some(VK_RIGHT), 1.1),
        ],
    ];

    const KEY_GROUPS: &[(&str, &[u32])] = &[
        (
            "Navigation",
            &[
                VK_LEFT, VK_DOWN, VK_UP, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT,
            ],
        ),
        (
            "Editing",
            &[
                VK_BACK,
                VK_DELETE,
                VK_INSERT,
                VK_TAB,
                VK_RETURN,
                VK_ESCAPE,
                VK_SPACE,
                VK_SNAPSHOT,
            ],
        ),
        (
            "Letters",
            &[
                0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e,
                0x4f, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a,
            ],
        ),
        (
            "Numbers",
            &[0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30],
        ),
        (
            "Function",
            &[
                0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x7b,
            ],
        ),
        (
            "Symbols",
            &[
                0xba, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf, 0xc0, 0xdb, 0xdc, 0xdd, 0xde,
            ],
        ),
        (
            "Mouse",
            &[VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2],
        ),
    ];

    impl RustSpaceApp {
        fn new(settings: Settings, saved_settings: Settings, notice: Option<String>) -> Self {
            Self {
                saved_settings,
                settings,
                choices: key_choices(),
                notice: notice.unwrap_or_default(),
                is_error: false,
                selected_key: None,
                capturing: false,
                picker_open: false,
                picker_search: String::new(),
                apps_open: false,
                app_input: String::new(),
                open_windows: Vec::new(),
                update_receiver: None,
                update_status: None,
            }
        }

        fn has_unsaved_changes(&self) -> bool {
            self.settings != self.saved_settings
        }

        fn binding_index(&self, input_vk: u32) -> Option<usize> {
            self.settings
                .bindings
                .iter()
                .position(|binding| binding.input == input_vk)
        }

        fn set_output_for_selected(&mut self, output_vk: u32) {
            let Some(input_vk) = self.selected_key else {
                return;
            };
            if let Some(index) = self.binding_index(input_vk) {
                self.settings.bindings[index].output = output_vk;
            } else {
                self.settings.bindings.push(Binding {
                    input: input_vk,
                    output: output_vk,
                    modifiers: Modifiers::default(),
                });
            }
            self.capturing = false;
            self.picker_open = false;
            self.is_error = false;
            self.notice.clear();
        }

        fn remove_selected(&mut self) {
            if let Some(input_vk) = self.selected_key {
                self.settings
                    .bindings
                    .retain(|binding| binding.input != input_vk);
            }
            self.selected_key = None;
            self.capturing = false;
            self.picker_open = false;
            self.is_error = false;
            self.notice.clear();
        }

        fn add_disabled_app(&mut self, value: &str) {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return;
            }
            let lower = trimmed.to_ascii_lowercase();
            if !self
                .settings
                .disabled_apps
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&lower))
            {
                self.settings.disabled_apps.push(trimmed.to_string());
            }
            self.app_input.clear();
        }

        fn capture_key(&mut self, ctx: &egui::Context) {
            if !self.capturing && !self.picker_open && !self.apps_open {
                return;
            }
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
            if key == egui::Key::Escape && (self.picker_open || self.capturing || self.apps_open) {
                self.capturing = false;
                self.picker_open = false;
                self.apps_open = false;
                return;
            }
            if !self.capturing {
                return;
            }
            let Some(vk) = egui_key_to_vk(key) else {
                return;
            };
            if !self.choices.iter().any(|choice| choice.vk == vk) {
                return;
            }
            self.set_output_for_selected(vk);
        }

        fn save(&mut self) {
            if has_duplicate_inputs(&self.settings.bindings) {
                self.notice = "Duplicate trigger keys found.".into();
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
                            self.notice.clear();
                            self.is_error = false;
                        }
                        (Err(error), _) => {
                            self.notice = format!("Saved, startup failed: {error}");
                            self.is_error = true;
                        }
                        (_, Err(error)) => {
                            self.notice = format!("Saved, apply failed: {error}");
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

        fn export_config(&mut self) {
            let Some(path) = pick_config_file(true) else {
                return;
            };
            match export_settings_to_file(&self.settings, &path) {
                Ok(()) => {
                    self.notice = "Config exported.".into();
                    self.is_error = false;
                }
                Err(error) => {
                    self.notice = error;
                    self.is_error = true;
                }
            }
        }

        fn load_config(&mut self) {
            let Some(path) = pick_config_file(false) else {
                return;
            };
            match load_settings_from_file(&path) {
                Ok((settings, dropped)) => {
                    self.settings = settings;
                    self.selected_key = None;
                    self.capturing = false;
                    self.picker_open = false;
                    self.is_error = false;
                    self.notice = if dropped > 0 {
                        format!("Loaded (skipped {dropped} invalid) — click Save.")
                    } else {
                        "Loaded — click Save.".into()
                    };
                }
                Err(error) => {
                    self.notice = error;
                    self.is_error = true;
                }
            }
        }

        fn toggle_enabled(&mut self) {
            let enabled = !self.settings.enabled;
            self.settings.enabled = enabled;
            let mut persisted = self.saved_settings.clone();
            persisted.enabled = enabled;
            let save_result = save_settings(&persisted);
            let agent_result = notify_agent_enabled(enabled);
            match (save_result, agent_result) {
                (Ok(()), Ok(())) => {
                    self.saved_settings.enabled = enabled;
                    self.is_error = false;
                }
                (Err(error), _) => {
                    self.notice = format!("Could not save enable state: {error}");
                    self.is_error = true;
                }
                (Ok(()), Err(error)) => {
                    self.saved_settings.enabled = enabled;
                    self.notice = error;
                    self.is_error = true;
                }
            }
        }

        fn check_for_updates(&mut self) {
            let (sender, receiver) = mpsc::channel();
            self.update_receiver = Some(receiver);
            self.update_status = Some("Checking…".into());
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
                    self.update_status = Some(format!("Up to date (v{version})"));
                }
                Ok(UpdateResult::InstallerStarted(version)) => {
                    self.update_status = Some(format!("Installing v{version}…"));
                    exit_application();
                }
                Err(error) => {
                    self.update_status = None;
                    self.notice = error;
                    self.is_error = true;
                }
            }
        }

        fn draw_header(&mut self, ui: &mut egui::Ui, palette: &UiPalette) {
            egui::Frame::new()
                .fill(palette.surface)
                .inner_margin(egui::Margin::symmetric(20, 11))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("RustSpace")
                                .size(15.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.add_space(6.0);
                        let (dot_color, state_label) = if self.settings.enabled {
                            (palette.success, "Active")
                        } else {
                            (palette.muted, "Paused")
                        };
                        draw_status_dot(ui, dot_color);
                        ui.label(
                            egui::RichText::new(state_label)
                                .size(12.0)
                                .color(palette.muted),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if draw_toggle_switch(ui, self.settings.enabled, palette).clicked() {
                                self.toggle_enabled();
                            }
                            ui.add_space(10.0);
                            let theme_label = match self.settings.theme {
                                AppTheme::Light => "Dark",
                                AppTheme::Dark => "Light",
                            };
                            let theme_btn = egui::Button::new(
                                egui::RichText::new(theme_label)
                                    .size(12.0)
                                    .color(palette.muted),
                            )
                            .fill(egui::Color32::TRANSPARENT)
                            .stroke(egui::Stroke::new(1.0, palette.border))
                            .corner_radius(egui::CornerRadius::same(6));
                            if ui.add_sized([48.0, 24.0], theme_btn).clicked() {
                                self.settings.theme = match self.settings.theme {
                                    AppTheme::Light => AppTheme::Dark,
                                    AppTheme::Dark => AppTheme::Light,
                                };
                            }
                            ui.add_space(10.0);
                            ui.checkbox(
                                &mut self.settings.start_with_windows,
                                egui::RichText::new("Start with Windows")
                                    .size(12.0)
                                    .color(palette.muted),
                            );
                        });
                    });
                });
            let rect = ui.min_rect();
            ui.painter().line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                egui::Stroke::new(1.0, palette.border),
            );
        }

        fn draw_keyboard(&mut self, ui: &mut egui::Ui, palette: &UiPalette) {
            let by_input: HashMap<u32, Binding> = self
                .settings
                .bindings
                .iter()
                .map(|b| (b.input, *b))
                .collect();

            let kb_width = ui.available_width().max(520.0);
            let key_gap = 5.0;
            let key_h = 44.0;
            ui.allocate_ui_with_layout(
                egui::vec2(kb_width, key_h * 6.0 + key_gap * 5.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = key_gap;
                    for row in QWERTY_ROWS {
                        let total_grow: f32 = row.iter().map(|(_, _, g)| *g).sum();
                        let usable_w = kb_width - key_gap * (row.len().saturating_sub(1) as f32);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = key_gap;
                            for &(label, bind_vk, grow) in *row {
                                let w = usable_w * (grow / total_grow);
                                let is_space = bind_vk == Some(VK_SPACE);
                                let mapped = bind_vk.and_then(|vk| by_input.get(&vk));
                                let is_selected = bind_vk.is_some() && bind_vk == self.selected_key;

                                let (bg, border, fg) = if bind_vk.is_none() {
                                    (palette.subtle, palette.border, palette.muted)
                                } else if is_space {
                                    (palette.kb_space, palette.kb_space, palette.kb_space_fg)
                                } else if mapped.is_some() {
                                    (
                                        palette.kb_mapped,
                                        if is_selected {
                                            palette.ring
                                        } else {
                                            palette.kb_mapped_border
                                        },
                                        palette.kb_mapped_text,
                                    )
                                } else {
                                    (
                                        palette.surface,
                                        if is_selected {
                                            palette.ring
                                        } else {
                                            palette.border
                                        },
                                        palette.text,
                                    )
                                };

                                let sense = if bind_vk.is_some() && !is_space {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                };
                                let (rect, response) =
                                    ui.allocate_exact_size(egui::vec2(w, key_h), sense);
                                let is_hovered =
                                    bind_vk.is_some() && !is_space && response.hovered();
                                if is_selected {
                                    ui.painter().rect_stroke(
                                        rect.expand(1.5),
                                        egui::CornerRadius::same(8),
                                        egui::Stroke::new(2.0, palette.ring_soft),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                let draw_bg = if is_hovered {
                                    if mapped.is_some() {
                                        egui::Color32::from_rgba_unmultiplied(
                                            palette.ring.r(),
                                            palette.ring.g(),
                                            palette.ring.b(),
                                            52,
                                        )
                                    } else {
                                        palette.ring_soft
                                    }
                                } else {
                                    bg
                                };
                                ui.painter().rect(
                                    rect,
                                    egui::CornerRadius::same(7),
                                    draw_bg,
                                    egui::Stroke::new(if is_selected { 1.5 } else { 1.0 }, border),
                                    egui::StrokeKind::Inside,
                                );
                                if let Some(binding) = mapped {
                                    ui.painter().text(
                                        egui::pos2(rect.center().x, rect.center().y - 7.5),
                                        egui::Align2::CENTER_CENTER,
                                        label,
                                        egui::FontId::monospace(11.5),
                                        fg,
                                    );
                                    let legend = short_binding_legend(&self.choices, binding);
                                    ui.painter().text(
                                        egui::pos2(rect.center().x, rect.center().y + 8.5),
                                        egui::Align2::CENTER_CENTER,
                                        legend,
                                        egui::FontId::monospace(9.5),
                                        fg,
                                    );
                                } else {
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        label,
                                        if is_space {
                                            egui::FontId::proportional(11.5)
                                        } else {
                                            egui::FontId::monospace(11.0)
                                        },
                                        fg,
                                    );
                                }

                                if let Some(vk) = bind_vk {
                                    if !is_space {
                                        let tip = if let Some(b) = mapped {
                                            format_binding_summary(&self.choices, b)
                                        } else {
                                            format!(
                                                "Space + {} — click to select",
                                                key_label(&self.choices, vk)
                                            )
                                        };
                                        let response = response
                                            .on_hover_text(tip)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if response.clicked() {
                                            self.selected_key = Some(vk);
                                            self.capturing = false;
                                            self.picker_open = false;
                                        }
                                    }
                                }
                            }
                        });
                    }
                },
            );
        }

        fn draw_editor_bar(&mut self, ui: &mut egui::Ui, palette: &UiPalette) {
            egui::Frame::new()
                .fill(palette.surface)
                .stroke(egui::Stroke::new(1.0, palette.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    let row_w = ui.available_width();
                    ui.set_min_height(28.0);
                    let Some(selected_vk) = self.selected_key else {
                        let (msg, color) = if !self.notice.is_empty() {
                            (
                                self.notice.as_str(),
                                if self.is_error {
                                    palette.error
                                } else {
                                    palette.muted
                                },
                            )
                        } else if let Some(status) = &self.update_status {
                            (status.as_str(), palette.muted)
                        } else {
                            (
                                "Click any key on the keyboard to view, add, or edit its shortcut.",
                                palette.muted,
                            )
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2(row_w, 28.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(egui::RichText::new(msg).size(12.0).color(color));
                            },
                        );
                        return;
                    };

                    let existing_idx = self.binding_index(selected_vk);
                    let trigger_text = format!("Space + {}", key_label(&self.choices, selected_vk));

                    ui.allocate_ui_with_layout(
                        egui::vec2(row_w, 28.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let trig_frame = egui::Frame::new()
                                .fill(palette.kb_mapped)
                                .stroke(egui::Stroke::new(1.0, palette.kb_mapped_border))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 4));
                            trig_frame.show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(trigger_text)
                                        .monospace()
                                        .strong()
                                        .size(12.0)
                                        .color(palette.kb_mapped_text),
                                );
                            });
                            ui.label(
                                egui::RichText::new("->")
                                    .monospace()
                                    .size(12.0)
                                    .color(palette.muted),
                            );

                            let mut mods = existing_idx
                                .map(|i| self.settings.bindings[i].modifiers)
                                .unwrap_or_default();
                            let mut mods_changed = false;
                            for (val, label) in [
                                (&mut mods.ctrl, "Ctrl"),
                                (&mut mods.alt, "Alt"),
                                (&mut mods.shift, "Shift"),
                                (&mut mods.win, "Win"),
                            ] {
                                let on = *val;
                                let btn = egui::Button::new(
                                    egui::RichText::new(label).size(12.0).color(if on {
                                        palette.accent_fg
                                    } else {
                                        palette.muted
                                    }),
                                )
                                .fill(if on {
                                    palette.accent
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if on { palette.accent } else { palette.border },
                                ))
                                .corner_radius(egui::CornerRadius::same(5));
                                if ui.add_enabled(existing_idx.is_some(), btn).clicked() {
                                    *val = !*val;
                                    mods_changed = true;
                                }
                            }
                            if mods_changed {
                                if let Some(i) = existing_idx {
                                    self.settings.bindings[i].modifiers = mods;
                                }
                            }

                            ui.add_space(4.0);
                            let out_text = if self.capturing {
                                "Press key…".to_string()
                            } else if let Some(i) = existing_idx {
                                key_label(&self.choices, self.settings.bindings[i].output)
                            } else {
                                "Set key…".to_string()
                            };
                            let out_btn = egui::Button::new(
                                egui::RichText::new(out_text).monospace().size(12.0).color(
                                    if self.capturing {
                                        palette.ring
                                    } else if existing_idx.is_some() {
                                        palette.text
                                    } else {
                                        palette.muted
                                    },
                                ),
                            )
                            .fill(if self.capturing {
                                palette.ring_soft
                            } else {
                                palette.subtle
                            })
                            .stroke(egui::Stroke::new(
                                if self.capturing { 1.5 } else { 1.0 },
                                if self.capturing {
                                    palette.ring
                                } else {
                                    palette.border
                                },
                            ))
                            .corner_radius(egui::CornerRadius::same(6));
                            if ui
                                .add_sized([96.0, 26.0], out_btn)
                                .on_hover_text("Click, then press a physical key")
                                .clicked()
                            {
                                self.capturing = !self.capturing;
                            }

                            let picker_btn = egui::Button::new(
                                egui::RichText::new("...").size(12.0).color(palette.muted),
                            )
                            .fill(palette.subtle)
                            .stroke(egui::Stroke::new(1.0, palette.border))
                            .corner_radius(egui::CornerRadius::same(6));
                            if ui
                                .add_sized([28.0, 26.0], picker_btn)
                                .on_hover_text("Choose from key grid")
                                .clicked()
                            {
                                self.capturing = false;
                                self.picker_open = true;
                                self.picker_search.clear();
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let done_btn = egui::Button::new(
                                        egui::RichText::new("Done").size(12.0).color(palette.muted),
                                    )
                                    .fill(egui::Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::new(1.0, palette.border))
                                    .corner_radius(egui::CornerRadius::same(6));
                                    if ui.add_sized([50.0, 26.0], done_btn).clicked() {
                                        self.selected_key = None;
                                        self.capturing = false;
                                        self.picker_open = false;
                                    }
                                    if existing_idx.is_some() {
                                        let rm_btn = egui::Button::new(
                                            egui::RichText::new("Remove")
                                                .size(12.0)
                                                .color(palette.error),
                                        )
                                        .fill(egui::Color32::TRANSPARENT)
                                        .stroke(egui::Stroke::NONE);
                                        if ui.add(rm_btn).clicked() {
                                            self.remove_selected();
                                        }
                                    }
                                },
                            );
                        },
                    );
                });
        }

        fn draw_footer(&mut self, ui: &mut egui::Ui, palette: &UiPalette) {
            let rect = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [rect.left_top(), rect.right_top()],
                egui::Stroke::new(1.0, palette.border),
            );
            egui::Frame::new()
                .fill(palette.surface)
                .inner_margin(egui::Margin::symmetric(20, 10))
                .show(ui, |ui| {
                    let dirty = self.has_unsaved_changes();
                    ui.horizontal(|ui| {
                        let (dot_color, status_text, text_color) = if self.is_error {
                            (palette.error, "Error", palette.error)
                        } else if dirty {
                            (palette.warning, "Unsaved", palette.warning)
                        } else {
                            (palette.success, "Saved", palette.muted)
                        };
                        draw_status_dot(ui, dot_color);
                        ui.label(
                            egui::RichText::new(status_text)
                                .size(12.0)
                                .strong()
                                .color(text_color),
                        );
                        ui.label(egui::RichText::new("·").color(palette.muted));
                        let apps_label = if self.settings.disabled_apps.is_empty() {
                            "Apps".to_string()
                        } else {
                            format!("Apps ({})", self.settings.disabled_apps.len())
                        };
                        if footer_link_button(ui, &apps_label, palette.muted, palette.text, true)
                            .clicked()
                        {
                            self.capturing = false;
                            self.picker_open = false;
                            self.open_windows = list_open_window_exes();
                            self.apps_open = true;
                        }
                        if footer_link_button(ui, "Export", palette.muted, palette.text, true)
                            .clicked()
                        {
                            self.export_config();
                        }
                        if footer_link_button(ui, "Load", palette.muted, palette.text, true)
                            .clicked()
                        {
                            self.load_config();
                        }
                        if footer_link_button(ui, "Reset", palette.muted, palette.text, true)
                            .clicked()
                        {
                            self.settings = default_settings();
                            self.selected_key = None;
                            self.capturing = false;
                            self.picker_open = false;
                            self.notice.clear();
                            self.is_error = false;
                        }
                        if footer_link_button(
                            ui,
                            "Update",
                            palette.muted,
                            palette.text,
                            self.update_receiver.is_none(),
                        )
                        .clicked()
                        {
                            self.check_for_updates();
                        }
                        if footer_link_button(ui, "Quit", palette.error, palette.error, true)
                            .clicked()
                        {
                            exit_application();
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let save_btn = egui::Button::new(
                                egui::RichText::new("Save")
                                    .size(12.0)
                                    .strong()
                                    .color(palette.accent_fg),
                            )
                            .fill(palette.accent)
                            .corner_radius(egui::CornerRadius::same(6));
                            if ui.add_enabled(dirty, save_btn).clicked() {
                                self.save();
                            }
                            if dirty {
                                let discard_btn = egui::Button::new(
                                    egui::RichText::new("Discard")
                                        .size(12.0)
                                        .color(palette.muted),
                                )
                                .fill(egui::Color32::TRANSPARENT)
                                .stroke(egui::Stroke::new(1.0, palette.border))
                                .corner_radius(egui::CornerRadius::same(6));
                                if ui.add(discard_btn).clicked() {
                                    self.settings = self.saved_settings.clone();
                                    self.selected_key = None;
                                    self.capturing = false;
                                    self.picker_open = false;
                                    self.notice.clear();
                                    self.is_error = false;
                                }
                            }
                        });
                    });
                });
        }

        fn draw_key_picker_modal(&mut self, ctx: &egui::Context, palette: &UiPalette) {
            if !self.picker_open {
                return;
            }
            let current_output = self
                .selected_key
                .and_then(|k| self.binding_index(k))
                .map(|i| self.settings.bindings[i].output);
            let mut close_modal = false;
            let mut picked_vk = None;

            egui::Area::new(egui::Id::unique("rustspace_picker_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(0.0, 0.0))
                .show(ctx, |ui| {
                    let screen = ctx.content_rect();
                    let resp = ui.allocate_rect(screen, egui::Sense::click());
                    ui.painter()
                        .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(72));
                    if resp.clicked() {
                        close_modal = true;
                    }
                });

            egui::Window::new("Choose output key")
                .order(egui::Order::Tooltip)
                .collapsible(false)
                .resizable(false)
                .fixed_size(egui::vec2(470.0, 320.0))
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(
                    egui::Frame::new()
                        .fill(palette.surface)
                        .stroke(egui::Stroke::new(1.0, palette.border))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(14)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Choose output key")
                                .strong()
                                .size(13.0)
                                .color(palette.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Esc").size(11.0).color(palette.muted),
                                    )
                                    .fill(egui::Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::new(1.0, palette.border))
                                    .corner_radius(egui::CornerRadius::same(4)),
                                )
                                .clicked()
                            {
                                close_modal = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let search_resp = ui.add_sized(
                        [ui.available_width(), 26.0],
                        egui::TextEdit::singleline(&mut self.picker_search)
                            .hint_text("Search (e.g. left, home, f5, mouse)…"),
                    );
                    if self.picker_search.is_empty() && !search_resp.has_focus() {
                        search_resp.request_focus();
                    }
                    ui.add_space(8.0);
                    let query = self.picker_search.trim().to_ascii_lowercase();
                    egui::ScrollArea::vertical()
                        .max_height(225.0)
                        .show(ui, |ui| {
                            for (group_name, vks) in KEY_GROUPS {
                                let group_match = !query.is_empty()
                                    && group_name.to_ascii_lowercase().contains(&query);
                                let filtered: Vec<u32> = vks
                                    .iter()
                                    .copied()
                                    .filter(|vk| {
                                        if query.is_empty() || group_match {
                                            return true;
                                        }
                                        key_label(&self.choices, *vk)
                                            .to_ascii_lowercase()
                                            .contains(&query)
                                    })
                                    .collect();
                                if filtered.is_empty() {
                                    continue;
                                }
                                ui.label(
                                    egui::RichText::new(*group_name)
                                        .size(11.5)
                                        .color(palette.muted),
                                );
                                ui.add_space(2.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                                    for vk in filtered {
                                        let is_cur = current_output == Some(vk);
                                        let label = key_label(&self.choices, vk);
                                        let btn = egui::Button::new(
                                            egui::RichText::new(label)
                                                .monospace()
                                                .size(11.5)
                                                .color(if is_cur {
                                                    palette.accent_fg
                                                } else {
                                                    palette.text
                                                }),
                                        )
                                        .fill(if is_cur {
                                            palette.accent
                                        } else {
                                            palette.subtle
                                        })
                                        .stroke(egui::Stroke::new(
                                            1.0,
                                            if is_cur {
                                                palette.accent
                                            } else {
                                                palette.border
                                            },
                                        ))
                                        .corner_radius(egui::CornerRadius::same(6));
                                        if ui.add(btn).clicked() {
                                            picked_vk = Some(vk);
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                            }
                        });
                });

            if let Some(vk) = picked_vk {
                self.set_output_for_selected(vk);
            } else if close_modal {
                self.picker_open = false;
            }
        }
        fn draw_apps_modal(&mut self, ctx: &egui::Context, palette: &UiPalette) {
            if !self.apps_open {
                return;
            }
            let mut close_modal = false;
            let mut add_value: Option<String> = None;
            let mut remove_idx: Option<usize> = None;
            let mut refresh_windows = false;

            egui::Area::new(egui::Id::unique("rustspace_apps_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(0.0, 0.0))
                .show(ctx, |ui| {
                    let screen = ctx.content_rect();
                    let resp = ui.allocate_rect(screen, egui::Sense::click());
                    ui.painter()
                        .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(72));
                    if resp.clicked() {
                        close_modal = true;
                    }
                });

            egui::Window::new("Disabled apps")
                .order(egui::Order::Tooltip)
                .collapsible(false)
                .resizable(false)
                .fixed_size(egui::vec2(470.0, 340.0))
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(
                    egui::Frame::new()
                        .fill(palette.surface)
                        .stroke(egui::Stroke::new(1.0, palette.border))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(14)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Disabled apps")
                                .strong()
                                .size(13.0)
                                .color(palette.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Esc")
                                            .size(11.0)
                                            .color(palette.muted),
                                    )
                                    .fill(egui::Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::new(1.0, palette.border))
                                    .corner_radius(egui::CornerRadius::same(4)),
                                )
                                .clicked()
                            {
                                close_modal = true;
                            }
                        });
                    });
                    ui.label(
                        egui::RichText::new(
                            "Shortcuts pause automatically when focused on these apps or window titles.",
                        )
                        .size(11.5)
                        .color(palette.muted),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let input_w = (ui.available_width() - 62.0).max(160.0);
                        let resp = ui.add_sized(
                            [input_w, 26.0],
                            egui::TextEdit::singleline(&mut self.app_input)
                                .hint_text("e.g. cs2.exe, valorant, Elden Ring"),
                        );
                        let enter_pressed = resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let add_btn = egui::Button::new(
                            egui::RichText::new("Add")
                                .size(12.0)
                                .strong()
                                .color(palette.accent_fg),
                        )
                        .fill(palette.accent)
                        .corner_radius(egui::CornerRadius::same(6));
                        if ui.add_sized([54.0, 26.0], add_btn).clicked() || enter_pressed {
                            add_value = Some(self.app_input.clone());
                        }
                    });
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical()
                        .max_height(218.0)
                        .show(ui, |ui| {
                            if self.settings.disabled_apps.is_empty() {
                                ui.label(
                                    egui::RichText::new("No apps added yet.")
                                        .size(11.5)
                                        .color(palette.muted),
                                );
                            } else {
                                for (idx, app) in self.settings.disabled_apps.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(app)
                                                .monospace()
                                                .size(12.0)
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("Remove")
                                                                .size(11.0)
                                                                .color(palette.error),
                                                        )
                                                        .fill(egui::Color32::TRANSPARENT)
                                                        .stroke(egui::Stroke::NONE),
                                                    )
                                                    .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                            },
                                        );
                                    });
                                }
                            }

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Open windows")
                                        .size(11.5)
                                        .strong()
                                        .color(palette.muted),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Refresh")
                                                .size(11.0)
                                                .color(palette.muted),
                                        )
                                        .fill(egui::Color32::TRANSPARENT)
                                        .stroke(egui::Stroke::new(1.0, palette.border))
                                        .corner_radius(egui::CornerRadius::same(4)),
                                    )
                                    .clicked()
                                {
                                    refresh_windows = true;
                                }
                            });
                            ui.add_space(4.0);
                            for (exe, title) in &self.open_windows {
                                let already = self
                                    .settings
                                    .disabled_apps
                                    .iter()
                                    .any(|s| s.eq_ignore_ascii_case(exe));
                                let short_title: String = title.chars().take(36).collect();
                                let btn_label = if title.chars().count() > 36 {
                                    format!("{exe}  —  {short_title}...")
                                } else {
                                    format!("{exe}  —  {short_title}")
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(btn_label).size(11.5).color(if already {
                                        palette.muted
                                    } else {
                                        palette.text
                                    }),
                                )
                                .fill(palette.subtle)
                                .stroke(egui::Stroke::new(1.0, palette.border))
                                .corner_radius(egui::CornerRadius::same(6));
                                if ui
                                    .add_enabled(!already, btn)
                                    .on_hover_text("Click to add to disabled apps")
                                    .clicked()
                                {
                                    add_value = Some(exe.clone());
                                }
                            }
                        });
                });

            if let Some(value) = add_value {
                self.add_disabled_app(&value);
            }
            if let Some(idx) = remove_idx {
                self.settings.disabled_apps.remove(idx);
            }
            if refresh_windows {
                self.open_windows = list_open_window_exes();
            }
            if close_modal {
                self.apps_open = false;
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

            ui.painter()
                .rect_filled(ui.max_rect(), egui::CornerRadius::ZERO, palette.bg);
            egui::Frame::central_panel(ui.style())
                .fill(palette.bg)
                .inner_margin(egui::Margin::ZERO)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.draw_header(ui, &palette);
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(20, 12))
                        .show(ui, |ui| {
                            self.draw_keyboard(ui, &palette);
                        });
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 20,
                            right: 20,
                            top: 0,
                            bottom: 12,
                        })
                        .show(ui, |ui| {
                            self.draw_editor_bar(ui, &palette);
                        });
                    self.draw_footer(ui, &palette);
                });

            self.draw_key_picker_modal(&ctx, &palette);
            self.draw_apps_modal(&ctx, &palette);
        }

        fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            self.poll_update();
            if EXIT_REQUESTED.load(Ordering::Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn draw_toggle_switch(ui: &mut egui::Ui, on: bool, palette: &UiPalette) -> egui::Response {
        let size = egui::vec2(36.0, 20.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let bg = if on { palette.success } else { palette.border };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(10), bg);
        let knob_x = if on {
            rect.right() - 10.0
        } else {
            rect.left() + 10.0
        };
        ui.painter().circle_filled(
            egui::pos2(knob_x, rect.center().y),
            7.0,
            egui::Color32::WHITE,
        );
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn footer_link_button(
        ui: &mut egui::Ui,
        label: &str,
        base_color: egui::Color32,
        hover_color: egui::Color32,
        enabled: bool,
    ) -> egui::Response {
        let normal_galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(12.0),
            base_color,
        );
        let bold_galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(12.0),
            hover_color,
        );
        let text_width = normal_galley.size().x.max(bold_galley.size().x);
        let size = egui::vec2(text_width + 10.0, 22.0);
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let hovered = enabled && response.hovered();
        let color = if !enabled {
            base_color.gamma_multiply(0.5)
        } else if hovered {
            hover_color
        } else {
            base_color
        };
        let font = egui::FontId::proportional(12.0);
        let pos = rect.center();
        ui.painter()
            .text(pos, egui::Align2::CENTER_CENTER, label, font.clone(), color);
        if hovered {
            // Faux bold pass offset by 0.6px for crisp bolding without extra font files
            ui.painter().text(
                egui::pos2(pos.x + 0.6, pos.y),
                egui::Align2::CENTER_CENTER,
                label,
                font,
                color,
            );
        }
        if enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            response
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
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: Dword,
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
        mouse: MouseInput,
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

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: Dword,
        hwnd_owner: HWND,
        h_instance: Hinstance,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: Dword,
        n_filter_index: Dword,
        lpstr_file: *mut u16,
        n_max_file: Dword,
        lpstr_file_title: *mut u16,
        n_max_file_title: Dword,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: Dword,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: LPARAM,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: Dword,
        flags_ex: Dword,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> Bool;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> Bool;
    }

    const OFN_OVERWRITEPROMPT: Dword = 0x0002;
    const OFN_NOCHANGEDIR: Dword = 0x0008;
    const OFN_PATHMUSTEXIST: Dword = 0x0800;
    const OFN_FILEMUSTEXIST: Dword = 0x1000;

    fn pick_config_file(save: bool) -> Option<PathBuf> {
        let mut file_buf = vec![0u16; 1024];
        if save {
            let default_name: Vec<u16> = "rustspace-config.json".encode_utf16().collect();
            file_buf[..default_name.len()].copy_from_slice(&default_name);
        }
        let filter: Vec<u16> = "JSON files (*.json)\0*.json\0All files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let def_ext: Vec<u16> = "json\0".encode_utf16().collect();
        let title: Vec<u16> = if save {
            "Export RustSpace Config\0".encode_utf16().collect()
        } else {
            "Load RustSpace Config\0".encode_utf16().collect()
        };
        let flags = OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let mut ofn = OpenFileNameW {
            l_struct_size: size_of::<OpenFileNameW>() as Dword,
            hwnd_owner: null_mut(),
            h_instance: null_mut(),
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as Dword,
            lpstr_file_title: null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            flags,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: def_ext.as_ptr(),
            l_cust_data: 0,
            lpfn_hook: std::ptr::null(),
            lp_template_name: std::ptr::null(),
            pv_reserved: null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };
        let ok = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if ok == 0 {
            return None;
        }
        let end = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
    }

    fn export_settings_to_file(settings: &Settings, path: &Path) -> Result<(), String> {
        let contents = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
        write_file_atomic(path, &contents)
            .map_err(|error| format!("Could not export config: {error}"))
    }

    fn load_settings_from_file(path: &Path) -> Result<(Settings, usize), String> {
        let contents = std::fs::read_to_string(path)
            .map_err(|error| format!("Could not read config file: {error}"))?;
        let mut settings = serde_json::from_str::<Settings>(&contents)
            .map_err(|error| format!("Invalid config JSON: {error}"))?;
        let valid: HashSet<u32> = key_choices().into_iter().map(|key| key.vk).collect();
        let original_len = settings.bindings.len();
        settings.bindings.retain(|binding| {
            binding.input != VK_SPACE
                && !is_mouse_button_vk(binding.input)
                && valid.contains(&binding.input)
                && valid.contains(&binding.output)
        });
        let dropped = original_len.saturating_sub(settings.bindings.len());
        Ok((settings, dropped))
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
        fn GetAsyncKeyState(v_key: i32) -> i16;
        fn RegisterWindowMessageW(string: *const u16) -> Uint;
        fn SetTimer(hwnd: HWND, id_event: usize, elapse: Uint, timer_func: *const c_void) -> usize;
        fn KillTimer(hwnd: HWND, id_event: usize) -> Bool;
        fn EnumWindows(
            enum_func: unsafe extern "system" fn(HWND, LPARAM) -> Bool,
            l_param: LPARAM,
        ) -> Bool;
        fn GetWindowTextW(hwnd: HWND, string: *mut u16, max_count: i32) -> i32;
        fn IsWindowVisible(hwnd: HWND) -> Bool;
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

    fn mouse_input(vk: u32, key_up: bool) -> Input {
        let (flags, mouse_data) = match (vk, key_up) {
            (VK_LBUTTON, false) => (MOUSEEVENTF_LEFTDOWN, 0),
            (VK_LBUTTON, true) => (MOUSEEVENTF_LEFTUP, 0),
            (VK_RBUTTON, false) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (VK_RBUTTON, true) => (MOUSEEVENTF_RIGHTUP, 0),
            (VK_MBUTTON, false) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (VK_MBUTTON, true) => (MOUSEEVENTF_MIDDLEUP, 0),
            (VK_XBUTTON1, false) => (MOUSEEVENTF_XDOWN, XBUTTON1),
            (VK_XBUTTON1, true) => (MOUSEEVENTF_XUP, XBUTTON1),
            (VK_XBUTTON2, false) => (MOUSEEVENTF_XDOWN, XBUTTON2),
            (VK_XBUTTON2, true) => (MOUSEEVENTF_XUP, XBUTTON2),
            _ => (0, 0),
        };
        Input {
            kind: INPUT_MOUSE,
            data: InputData {
                mouse: MouseInput {
                    dx: 0,
                    dy: 0,
                    mouse_data,
                    flags,
                    time: 0,
                    extra_info: 0,
                },
            },
        }
    }

    fn keyboard_input(vk: u32, key_up: bool) -> Input {
        if is_mouse_button_vk(vk) {
            return mouse_input(vk, key_up);
        }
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

    fn sync_hook_physical_mods() {
        HOOK_STATE.with(|state| {
            let mut state = state.borrow_mut();
            if state.has_physical_mods() {
                state.sync_physical_mods(|vk| unsafe {
                    (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0
                });
            }
        });
    }

    fn reconcile_stuck_keys() {
        sync_hook_physical_mods();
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

    fn is_foreground_app_disabled() -> bool {
        if !HAS_DISABLED_APPS.load(Ordering::Relaxed) {
            return false;
        }
        let fg = unsafe { GetForegroundWindow() };
        let fg_id = fg as usize;
        if fg_id == LAST_FG_HWND.load(Ordering::Relaxed) {
            return LAST_FG_DISABLED.load(Ordering::Relaxed);
        }
        let blocked = if fg.is_null() {
            false
        } else {
            let mut title_buf = [0u16; 256];
            let title_len =
                unsafe { GetWindowTextW(fg, title_buf.as_mut_ptr(), title_buf.len() as i32) };
            let title = if title_len > 0 {
                String::from_utf16_lossy(&title_buf[..title_len as usize])
            } else {
                String::new()
            };
            let mut pid: Dword = 0;
            unsafe {
                GetWindowThreadProcessId(fg, &mut pid);
            }
            let exe_name = if pid != 0 {
                process_exe_lower(pid)
                    .and_then(|p| p.rsplit(['\\', '/']).next().map(str::to_string))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            disabled_apps_store().read().ok().is_some_and(|apps| {
                crate::core_logic::matches_disabled_app(&apps, &exe_name, &title)
            })
        };
        let was_blocked = LAST_FG_DISABLED.swap(blocked, Ordering::Relaxed);
        LAST_FG_HWND.store(fg_id, Ordering::Relaxed);
        if blocked && !was_blocked {
            release_all_held_keys();
        }
        blocked
    }

    struct OpenWindowList {
        self_pid: Dword,
        seen: HashSet<String>,
        items: Vec<(String, String)>, // (exe_name, title)
    }

    unsafe extern "system" fn enum_open_windows_proc(hwnd: HWND, l_param: LPARAM) -> Bool {
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut title_buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
        if len <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&title_buf[..len as usize]);
        let mut pid: Dword = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        let list = unsafe { &mut *(l_param as *mut OpenWindowList) };
        if pid == 0 || pid == list.self_pid {
            return 1;
        }
        let Some(full_path) = process_exe_lower(pid) else {
            return 1;
        };
        let exe_name = full_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full_path)
            .to_string();
        if exe_name == "rustspace.exe" || exe_name == "applicationframehost.exe" {
            return 1;
        }
        if list.seen.insert(exe_name.clone()) {
            list.items.push((exe_name, title));
        }
        1
    }

    fn list_open_window_exes() -> Vec<(String, String)> {
        let mut list = OpenWindowList {
            self_pid: std::process::id(),
            seen: HashSet::new(),
            items: Vec::new(),
        };
        unsafe {
            EnumWindows(
                enum_open_windows_proc,
                (&mut list as *mut OpenWindowList) as LPARAM,
            );
        }
        list.items.sort_by(|a, b| a.0.cmp(&b.0));
        list.items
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

        // Clear any stale modifier state (e.g., Win key-up swallowed by Task View / UAC)
        // before processing chords so Win+Ctrl+1 never loses its Win modifier.
        sync_hook_physical_mods();
        let enabled = ENABLED.load(Ordering::Relaxed) && !is_foreground_app_disabled();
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
            // If a single callback emits both down and up events (e.g. a quick Permissive Hold tap),
            // split into two SendInput batches so Windows Shell/browsers reliably see the chord.
            let has_down = events.iter().any(|(_, up)| !up);
            let split_idx = if has_down {
                events.iter().position(|(_, up)| *up)
            } else {
                None
            };
            unsafe {
                if let Some(idx) = split_idx {
                    if idx > 0 {
                        send_events(&events[..idx]);
                        send_events(&events[idx..]);
                    } else {
                        send_events(&events);
                    }
                } else {
                    send_events(&events);
                }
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
                .with_inner_size([760.0, 456.0])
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

    const MAX_PENDING_KEYS: usize = 8;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PendingKey {
        vk: u32,
        binding: TapBinding,
    }

    pub fn is_modifier_key(vk: u32) -> bool {
        matches!(vk, 0x10 | 0x11 | 0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
    }

    pub struct HookState {
        space_held: bool,
        space_used: bool,
        space_blocked: bool,
        pending: [Option<PendingKey>; MAX_PENDING_KEYS],
        pending_len: usize,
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
                pending: [None; MAX_PENDING_KEYS],
                pending_len: 0,
                held_outputs: [None; 256],
                synthetic_mod_counts: [0; 4],
                physical_mod_vks: [false; 256],
            }
        }

        pub fn has_active_keys(&self) -> bool {
            self.space_held || self.pending_len > 0 || self.held_outputs.iter().any(Option::is_some)
        }

        fn has_pending_vk(&self, vk: u32) -> bool {
            self.pending[..self.pending_len]
                .iter()
                .flatten()
                .any(|entry| entry.vk == vk)
        }

        fn clear_pending(&mut self) {
            self.pending = [None; MAX_PENDING_KEYS];
            self.pending_len = 0;
        }

        fn flush_pending_as_typing(&mut self, out: &mut Vec<(u32, bool)>) {
            out.push((VK_SPACE, false));
            for index in 0..self.pending_len {
                if let Some(entry) = self.pending[index].take() {
                    out.push((entry.vk, false));
                }
            }
            self.pending_len = 0;
        }

        fn commit_pending(&mut self, out: &mut Vec<(u32, bool)>) {
            self.space_used = true;
            let mut entries = [None; MAX_PENDING_KEYS];
            let len = self.pending_len;
            entries[..len].copy_from_slice(&self.pending[..len]);
            self.clear_pending();
            for entry in entries[..len].iter().flatten() {
                self.held_outputs[entry.vk as usize] = Some(HeldOutput {
                    output: entry.binding.output,
                    modifiers: entry.binding.modifiers,
                });
                self.emit_chord_down(entry.binding, out);
            }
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

        pub fn has_physical_mods(&self) -> bool {
            const MOD_VKS: [u32; 11] = [
                0x10, 0x11, 0x12, 0x5b, 0x5c, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5,
            ];
            MOD_VKS.iter().any(|&vk| self.physical_mod_vks[vk as usize])
        }

        pub fn sync_physical_mods<F>(&mut self, is_down: F)
        where
            F: Fn(u32) -> bool,
        {
            const MOD_VKS: [u32; 11] = [
                0x10, 0x11, 0x12, 0x5b, 0x5c, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5,
            ];
            for vk in MOD_VKS {
                if self.physical_mod_vks[vk as usize] && !is_down(vk) {
                    self.physical_mod_vks[vk as usize] = false;
                }
            }
        }

        fn emit_chord_down(&mut self, binding: TapBinding, out: &mut Vec<(u32, bool)>) {
            // Press Win before Ctrl so Windows Shell taskbar shortcuts (Win+Ctrl+1..9) match reliably.
            let mods = [
                (binding.modifiers.win, 3usize, VK_LWIN),
                (binding.modifiers.ctrl, 0usize, VK_CONTROL),
                (binding.modifiers.alt, 1usize, VK_MENU),
                (binding.modifiers.shift, 2usize, VK_SHIFT),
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
                (held.modifiers.shift, 2usize, VK_SHIFT),
                (held.modifiers.alt, 1usize, VK_MENU),
                (held.modifiers.ctrl, 0usize, VK_CONTROL),
                (held.modifiers.win, 3usize, VK_LWIN),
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
                        self.clear_pending();
                    }
                    self.space_held = true;
                } else {
                    if !self.space_held {
                        return false;
                    }
                    if self.pending_len > 0 {
                        // Space released before any buffered mapped key: typing rollover.
                        self.flush_pending_as_typing(out);
                        out.push((VK_SPACE, true));
                    } else if self.space_blocked {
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
                if self.pending_len > 0 && self.has_pending_vk(vk) {
                    // Permissive Hold: a buffered mapped key released while Space is still held.
                    self.commit_pending(out);
                    if let Some(held) = self.held_outputs[index].take() {
                        self.emit_chord_up(held, out);
                    }
                    return true;
                }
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

            if self.pending_len > 0 && self.has_pending_vk(vk) {
                // Auto-repeat while still holding Space means the user intends the chord.
                self.commit_pending(out);
                return true;
            }

            if self.space_held {
                let binding = if enabled { lookup(vk) } else { None };
                if let Some(binding) = binding {
                    if self.space_used {
                        self.held_outputs[index] = Some(HeldOutput {
                            output: binding.output,
                            modifiers: binding.modifiers,
                        });
                        self.emit_chord_down(binding, out);
                    } else if self.pending_len < MAX_PENDING_KEYS {
                        self.pending[self.pending_len] = Some(PendingKey { vk, binding });
                        self.pending_len += 1;
                    } else {
                        self.flush_pending_as_typing(out);
                        self.space_used = true;
                        self.space_blocked = true;
                        out.push((vk, false));
                    }
                    return true;
                } else if !is_modifier_key(vk) && !self.space_used {
                    self.flush_pending_as_typing(out);
                    self.space_used = true;
                    self.space_blocked = true;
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
            if self.space_held && self.pending_len == 0 {
                if self.space_blocked {
                    out.push((VK_SPACE, true));
                } else if !self.space_used {
                    out.push((VK_SPACE, false));
                    out.push((VK_SPACE, true));
                }
            }
            self.clear_pending();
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

    pub fn matches_disabled_app(patterns: &[String], exe_name: &str, window_title: &str) -> bool {
        if patterns.is_empty() {
            return false;
        }
        let exe_lower = exe_name.to_ascii_lowercase();
        let title_lower = window_title.to_ascii_lowercase();
        patterns.iter().any(|raw| {
            let pattern = raw.trim().to_ascii_lowercase();
            if pattern.is_empty() {
                return false;
            }
            exe_lower.contains(&pattern) || title_lower.contains(&pattern)
        })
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
    use super::core_logic::{
        HookState, Modifiers, TapBinding, VK_SPACE, matches_disabled_app, sha256_hex,
    };

    #[test]
    fn disabled_app_matching_checks_exe_and_title() {
        let patterns = vec!["valorant.exe".to_string(), "elden ring".to_string()];
        assert!(matches_disabled_app(&patterns, "VALORANT.exe", ""));
        assert!(matches_disabled_app(&patterns, "game.exe", "ELDEN RING"));
        assert!(!matches_disabled_app(
            &patterns,
            "code.exe",
            "main.rs - Visual Studio Code"
        ));
        assert!(!matches_disabled_app(&[], "valorant.exe", "VALORANT"));
    }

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
        // Buffered until either a mapped key releases or Space releases
        assert!(out.is_empty());

        // Press S while A is still held: both remain buffered
        state.handle_key(0x53, true, true, lookup, &mut out);
        assert!(out.is_empty());

        // Release A while S is still held: Permissive Hold commits both chords, releases A,
        // and keeps Ctrl/Win held because S is still active.
        state.handle_key(0x41, false, true, lookup, &mut out);
        assert_eq!(
            out,
            vec![
                (0x5b, false),
                (0x11, false),
                (0x31, false),
                (0x32, false),
                (0x31, true),
            ]
        );
        out.clear();

        // Release S: now Ctrl/Win should release
        state.handle_key(0x53, false, true, lookup, &mut out);
        assert_eq!(out, vec![(0x32, true), (0x11, true), (0x5b, true)]);
    }

    #[test]
    fn stale_physical_win_is_cleared_before_win_ctrl_chord() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let win_ctrl_1 = TapBinding {
            output: 0x31,
            modifiers: Modifiers {
                ctrl: true,
                win: true,
                ..Modifiers::default()
            },
        };
        // Simulate Win key-down seen, but Win key-up swallowed by Task View / app switch.
        state.handle_key(0x5b, true, true, |_| None, &mut out);
        assert!(state.has_physical_mods());
        out.clear();

        // OS reports Win is NOT actually held anymore.
        state.sync_physical_mods(|_| false);
        assert!(!state.has_physical_mods());

        // Space + A tap must include BOTH Win (0x5b) and Ctrl (0x11), not just Ctrl+1!
        state.handle_key(VK_SPACE, true, true, |_| Some(win_ctrl_1), &mut out);
        state.handle_key(0x41, true, true, |_| Some(win_ctrl_1), &mut out);
        state.handle_key(0x41, false, true, |_| Some(win_ctrl_1), &mut out);
        assert_eq!(
            out,
            vec![
                (0x5b, false),
                (0x11, false),
                (0x31, false),
                (0x31, true),
                (0x11, true),
                (0x5b, true),
            ]
        );
    }

    #[test]
    fn rollover_space_then_mapped_key_types_normally() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let a_binding = TapBinding {
            output: 0x31,
            modifiers: Modifiers {
                ctrl: true,
                win: true,
                ..Modifiers::default()
            },
        };
        // Space down, A down (mapped), Space up BEFORE A up -> typing rollover
        assert!(state.handle_key(VK_SPACE, true, true, |_| Some(a_binding), &mut out));
        assert!(state.handle_key(0x41, true, true, |_| Some(a_binding), &mut out));
        assert!(out.is_empty());

        assert!(state.handle_key(VK_SPACE, false, true, |_| Some(a_binding), &mut out));
        assert_eq!(
            out,
            vec![(VK_SPACE, false), (0x41, false), (VK_SPACE, true)]
        );
        out.clear();

        // A up passes through to Windows normally
        assert!(!state.handle_key(0x41, false, true, |_| Some(a_binding), &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn rollover_mapped_then_unmapped_flushes_as_typing() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let lookup = |vk| match vk {
            0x41 => Some(TapBinding {
                output: 0x31,
                modifiers: Modifiers {
                    ctrl: true,
                    win: true,
                    ..Modifiers::default()
                },
            }),
            _ => None,
        };
        // Space down, A down (mapped), N down (unmapped) -> flush " an"
        assert!(state.handle_key(VK_SPACE, true, true, lookup, &mut out));
        assert!(state.handle_key(0x41, true, true, lookup, &mut out));
        assert!(out.is_empty());

        assert!(state.handle_key(0x4e, true, true, lookup, &mut out));
        assert_eq!(out, vec![(VK_SPACE, false), (0x41, false), (0x4e, false)]);
        out.clear();

        assert!(state.handle_key(VK_SPACE, false, true, lookup, &mut out));
        assert_eq!(out, vec![(VK_SPACE, true)]);
        assert!(!state.handle_key(0x41, false, true, lookup, &mut out));
        assert!(!state.handle_key(0x4e, false, true, lookup, &mut out));
    }

    #[test]
    fn permissive_hold_fires_chord_when_mapped_key_releases_first() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let left = TapBinding {
            output: 0x25,
            modifiers: Modifiers::default(),
        };
        assert!(state.handle_key(VK_SPACE, true, true, |_| Some(left), &mut out));
        assert!(state.handle_key(0x48, true, true, |_| Some(left), &mut out));
        assert!(out.is_empty());

        // H releases while Space is still held -> fires Left down/up
        assert!(state.handle_key(0x48, false, true, |_| Some(left), &mut out));
        assert_eq!(out, vec![(0x25, false), (0x25, true)]);
        out.clear();

        // Subsequent mapped key while Space is still held fires immediately
        assert!(state.handle_key(0x48, true, true, |_| Some(left), &mut out));
        assert_eq!(out, vec![(0x25, false)]);
        out.clear();

        assert!(state.handle_key(0x48, false, true, |_| Some(left), &mut out));
        assert_eq!(out, vec![(0x25, true)]);
        out.clear();

        // Releasing Space after a chord emits nothing
        assert!(state.handle_key(VK_SPACE, false, true, |_| Some(left), &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn auto_repeat_while_space_held_commits_chord() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let left = TapBinding {
            output: 0x25,
            modifiers: Modifiers::default(),
        };
        assert!(state.handle_key(VK_SPACE, true, true, |_| Some(left), &mut out));
        assert!(state.handle_key(0x48, true, true, |_| Some(left), &mut out));
        assert!(out.is_empty());

        // Repeated H key-down commits the pending chord immediately
        assert!(state.handle_key(0x48, true, true, |_| Some(left), &mut out));
        assert_eq!(out, vec![(0x25, false)]);
        out.clear();

        assert!(state.handle_key(0x48, false, true, |_| Some(left), &mut out));
        assert_eq!(out, vec![(0x25, true)]);
    }

    #[test]
    fn held_output_releases_even_when_space_blocked() {
        let mut state = HookState::new();
        let mut out = Vec::new();
        let left = TapBinding {
            output: 0x25,
            modifiers: Modifiers::default(),
        };
        // Hold Space + H (repeat commits chord), release Space while holding H
        state.handle_key(VK_SPACE, true, true, |_| Some(left), &mut out);
        state.handle_key(0x48, true, true, |_| Some(left), &mut out);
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
        state.handle_key(0x48, true, true, |_| Some(binding), &mut out);
        out.clear();

        // Simulate elevated window / lock screen eating all key-ups
        state.reconcile_stuck_keys(|_| false, &mut out);
        assert_eq!(out, vec![(0x25, true), (0x11, true)]);
        assert!(!state.has_active_keys());
    }
}
