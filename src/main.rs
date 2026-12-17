#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("RustSpace currently supports Windows only.");
}

#[cfg(windows)]
mod windows_app {
    use eframe::egui;
    use serde::{Deserialize, Serialize};
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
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
        DestroyIcon, DestroyMenu, DestroyWindow, GetCursorPos, HICON, KillTimer, LR_DEFAULTCOLOR,
        MF_STRING, RegisterClassW, SetForegroundWindow, SetTimer, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenu, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP,
        WM_TIMER, WNDCLASSW,
    };

    type Bool = i32;
    type Dword = u32;
    type Uint = u32;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;
    type Hhook = *mut c_void;
    type Hinstance = *mut c_void;

    const WH_KEYBOARD_LL: i32 = 13;
    const HC_ACTION: i32 = 0;
    const WM_KEYDOWN: Uint = 0x0100;
    const WM_KEYUP: Uint = 0x0101;
    const WM_SYSKEYDOWN: Uint = 0x0104;
    const WM_SYSKEYUP: Uint = 0x0105;
    const LLKHF_INJECTED: Dword = 0x10;
    const INPUT_KEYBOARD: Dword = 1;
    const KEYEVENTF_KEYUP: Dword = 0x0002;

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
    const MENU_SHOW: i32 = 1;
    const MENU_EXIT: i32 = 2;
    const GITHUB_LATEST_RELEASE: &str =
        "https://api.github.com/repos/cutbypham/rustspace/releases/latest";
    const GITHUB_RELEASE_DOWNLOAD_PREFIX: &str =
        "https://github.com/cutbypham/rustspace/releases/download/";
    static GUI_CONTEXT: OnceLock<egui::Context> = OnceLock::new();
    static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);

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
        #[serde(default = "default_space_hold_delay_ms")]
        space_hold_delay_ms: u32,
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

    const DEFAULT_SPACE_HOLD_DELAY_MS: u32 = 20;
    const MAX_SPACE_HOLD_DELAY_MS: u32 = 100;

    fn default_space_hold_delay_ms() -> u32 {
        DEFAULT_SPACE_HOLD_DELAY_MS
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
            space_hold_delay_ms: DEFAULT_SPACE_HOLD_DELAY_MS,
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
        if settings.bindings.is_empty() {
            settings.bindings = default_bindings();
        }
        settings.space_hold_delay_ms = settings.space_hold_delay_ms.min(MAX_SPACE_HOLD_DELAY_MS);
        let valid: HashSet<u32> = key_choices().into_iter().map(|key| key.vk).collect();
        if settings.bindings.iter().any(|binding| {
            binding.input == VK_SPACE
                || !valid.contains(&binding.input)
                || !valid.contains(&binding.output)
        }) {
            return (
                default_settings(),
                Some("The saved key bindings were invalid; defaults were loaded.".into()),
            );
        }
        let notice = migrated
            .then(|| "Loaded earlier settings. Save to move them to %APPDATA%\\RustSpace.".into());
        (settings, notice)
    }

    fn save_settings(settings: &Settings) -> Result<(), String> {
        let path = config_path()?;
        let folder = path
            .parent()
            .ok_or_else(|| "Could not find the settings folder.".to_string())?;
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("Could not create settings folder: {error}"))?;
        let contents = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
        std::fs::write(path, contents).map_err(|error| format!("Could not save settings: {error}"))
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
    static SPACE_HOLD_DELAY_MS: AtomicU32 = AtomicU32::new(DEFAULT_SPACE_HOLD_DELAY_MS);

    fn apply_settings(settings: &Settings) {
        if let Ok(mut map) = mapping_store().write() {
            map.clear();
            for binding in &settings.bindings {
                map.entry(binding.input).or_insert(*binding);
            }
        }
        ENABLED.store(settings.enabled, Ordering::Relaxed);
        SPACE_HOLD_DELAY_MS.store(settings.space_hold_delay_ms, Ordering::Relaxed);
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
        fn new(settings: Settings, notice: Option<String>) -> Self {
            Self {
                saved_settings: settings.clone(),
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
                    apply_settings(&self.settings);
                    self.saved_settings = self.settings.clone();
                    match set_start_with_windows(self.settings.start_with_windows) {
                        Ok(()) => {
                            self.notice = "Settings saved and applied.".into();
                            self.is_error = false;
                        }
                        Err(error) => {
                            self.notice = format!(
                                "Settings saved, but startup could not be updated: {error}"
                            );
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
            if ui.input(|input| input.viewport().close_requested()) {
                if EXIT_REQUESTED.load(Ordering::Relaxed) {
                    return;
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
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
                            ENABLED.store(enabled, Ordering::Relaxed);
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
                    ui.horizontal(|ui| {
                        ui.label("Space hold delay");
                        ui.add(
                            egui::Slider::new(
                                &mut self.settings.space_hold_delay_ms,
                                0..=MAX_SPACE_HOLD_DELAY_MS,
                            )
                            .step_by(5.0)
                            .suffix(" ms"),
                        )
                        .on_hover_text(
                            "Mapped keys pressed before this hold threshold are buffered. Releasing Space early replays them as normal typing. Set to 0 for immediate shortcuts.",
                        );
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
                    if self.is_error {
                        ui.colored_label(palette.error, &self.notice);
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

    #[derive(Clone, Copy)]
    struct HeldOutput {
        output: u32,
        modifiers: Modifiers,
    }

    #[derive(Clone, Copy)]
    struct BufferedKeyEvent {
        vk: u32,
        key_up: bool,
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
    }

    static mut SPACE_HELD: bool = false;
    static mut SPACE_USED: bool = false;
    static mut SPACE_BLOCKED: bool = false;
    static mut SPACE_LAYER_ACTIVE: bool = false;
    static mut SPACE_DOWN_TIME: Dword = 0;
    static mut HELD_OUTPUTS: [Option<HeldOutput>; 256] = [None; 256];
    const MAX_BUFFERED_KEY_EVENTS: usize = 64;
    const SPACE_HOLD_TIMER_ID_BASE: usize = 0x5253_0000;
    static mut BUFFERED_KEY_EVENTS: [Option<BufferedKeyEvent>; MAX_BUFFERED_KEY_EVENTS] =
        [None; MAX_BUFFERED_KEY_EVENTS];
    static mut BUFFERED_KEY_EVENT_COUNT: usize = 0;
    static mut PENDING_KEYS: [bool; 256] = [false; 256];
    static mut PENDING_BINDINGS: [Option<Binding>; 256] = [None; 256];
    static mut TRAY_TIMER_HWND: HWND = null_mut();
    static mut SPACE_HOLD_TIMER_SEQUENCE: usize = 0;
    static mut ACTIVE_SPACE_HOLD_TIMER_ID: usize = 0;

    fn keyboard_input(vk: u32, key_up: bool) -> Input {
        Input {
            kind: INPUT_KEYBOARD,
            data: InputData {
                keyboard: KeyboardInput {
                    vk: vk as u16,
                    scan: 0,
                    flags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    extra_info: 0,
                },
            },
        }
    }

    const MAX_INPUT_EVENTS: usize = 5;

    fn modifier_keys(modifiers: Modifiers, keys: &mut [u32; 4]) -> usize {
        let mut count = 0;
        if modifiers.ctrl {
            keys[count] = 0x11;
            count += 1;
        }
        if modifiers.alt {
            keys[count] = 0x12;
            count += 1;
        }
        if modifiers.shift {
            keys[count] = 0x10;
            count += 1;
        }
        if modifiers.win {
            keys[count] = 0x5b;
            count += 1;
        }
        count
    }

    unsafe fn send_events(events: &[(u32, bool)]) {
        debug_assert!(events.len() <= MAX_INPUT_EVENTS);
        let count = events.len().min(MAX_INPUT_EVENTS);
        let mut inputs = [keyboard_input(0, false); MAX_INPUT_EVENTS];
        for (input, (vk, up)) in inputs.iter_mut().zip(events.iter()).take(count) {
            *input = keyboard_input(*vk, *up);
        }
        // SAFETY: `inputs` contains valid Win32 INPUT layouts for this call.
        unsafe {
            SendInput(count as Uint, inputs.as_ptr(), size_of::<Input>() as i32);
        }
    }

    unsafe fn send_key(vk: u32, key_up: bool) {
        unsafe {
            send_events(&[(vk, key_up)]);
        }
    }

    unsafe fn send_chord_down(binding: Binding) {
        let mut modifiers = [0; 4];
        let modifier_count = modifier_keys(binding.modifiers, &mut modifiers);
        let mut events = [(0, false); MAX_INPUT_EVENTS];
        for (event, vk) in events.iter_mut().zip(modifiers.iter()).take(modifier_count) {
            *event = (*vk, false);
        }
        events[modifier_count] = (binding.output, false);
        unsafe {
            send_events(&events[..=modifier_count]);
        }
    }

    unsafe fn send_chord_up(held: HeldOutput) {
        let mut modifiers = [0; 4];
        let modifier_count = modifier_keys(held.modifiers, &mut modifiers);
        let mut events = [(0, false); MAX_INPUT_EVENTS];
        events[0] = (held.output, true);
        for index in 0..modifier_count {
            events[index + 1] = (modifiers[modifier_count - index - 1], true);
        }
        unsafe {
            send_events(&events[..=modifier_count]);
        }
    }

    unsafe fn kill_space_hold_timer() {
        let hwnd = unsafe { TRAY_TIMER_HWND };
        let timer_id = unsafe { ACTIVE_SPACE_HOLD_TIMER_ID };
        if !hwnd.is_null() && timer_id != 0 {
            unsafe {
                KillTimer(hwnd, timer_id);
            }
        }
        unsafe {
            ACTIVE_SPACE_HOLD_TIMER_ID = 0;
        }
    }

    unsafe fn start_space_hold_timer(delay_ms: u32) {
        let hwnd = unsafe { TRAY_TIMER_HWND };
        if hwnd.is_null() {
            return;
        }
        unsafe {
            kill_space_hold_timer();
            SPACE_HOLD_TIMER_SEQUENCE = SPACE_HOLD_TIMER_SEQUENCE.wrapping_add(1);
            if SPACE_HOLD_TIMER_SEQUENCE == 0 {
                SPACE_HOLD_TIMER_SEQUENCE = 1;
            }
            let requested_id = SPACE_HOLD_TIMER_ID_BASE.wrapping_add(SPACE_HOLD_TIMER_SEQUENCE);
            let timer_id = SetTimer(hwnd, requested_id, delay_ms, None);
            if timer_id != 0 {
                ACTIVE_SPACE_HOLD_TIMER_ID = timer_id;
            }
        }
    }

    unsafe fn clear_buffered_keys() {
        let count = unsafe { BUFFERED_KEY_EVENT_COUNT };
        for index in 0..count {
            unsafe {
                BUFFERED_KEY_EVENTS[index] = None;
            }
        }
        unsafe {
            BUFFERED_KEY_EVENT_COUNT = 0;
        }
        for index in 0..256 {
            unsafe {
                PENDING_KEYS[index] = false;
                PENDING_BINDINGS[index] = None;
            }
        }
    }

    unsafe fn buffer_key_event(vk: u32, key_up: bool, binding: Option<Binding>) -> bool {
        let count = unsafe { BUFFERED_KEY_EVENT_COUNT };
        if count >= MAX_BUFFERED_KEY_EVENTS {
            return false;
        }
        unsafe {
            BUFFERED_KEY_EVENTS[count] = Some(BufferedKeyEvent { vk, key_up });
            BUFFERED_KEY_EVENT_COUNT = count + 1;
            if key_up {
                PENDING_KEYS[vk as usize] = false;
            } else {
                PENDING_KEYS[vk as usize] = true;
                if binding.is_some() {
                    PENDING_BINDINGS[vk as usize] = binding;
                }
            }
        }
        true
    }

    unsafe fn replay_buffered_keys_as_typing(current_event: Option<BufferedKeyEvent>) {
        unsafe {
            SPACE_BLOCKED = true;
            SPACE_USED = true;
            SPACE_LAYER_ACTIVE = false;
            kill_space_hold_timer();
            send_key(VK_SPACE, false);
            let count = BUFFERED_KEY_EVENT_COUNT;
            for index in 0..count {
                if let Some(event) = BUFFERED_KEY_EVENTS[index] {
                    send_key(event.vk, event.key_up);
                }
            }
            if let Some(event) = current_event {
                send_key(event.vk, event.key_up);
            }
            clear_buffered_keys();
        }
    }

    unsafe fn activate_space_layer() {
        if !ENABLED.load(Ordering::Relaxed)
            || !unsafe { SPACE_HELD }
            || unsafe { SPACE_BLOCKED || SPACE_LAYER_ACTIVE }
        {
            return;
        }
        unsafe {
            kill_space_hold_timer();
            SPACE_LAYER_ACTIVE = true;
            let count = BUFFERED_KEY_EVENT_COUNT;
            for event_index in 0..count {
                if let Some(event) = BUFFERED_KEY_EVENTS[event_index] {
                    let key_index = event.vk as usize;
                    if event.key_up {
                        let held = HELD_OUTPUTS[key_index];
                        HELD_OUTPUTS[key_index] = None;
                        if let Some(held) = held {
                            send_chord_up(held);
                        }
                    } else if let Some(binding) = PENDING_BINDINGS[key_index] {
                        SPACE_USED = true;
                        if let Some(prior) = HELD_OUTPUTS[key_index] {
                            send_key(prior.output, false);
                        } else {
                            HELD_OUTPUTS[key_index] = Some(HeldOutput {
                                output: binding.output,
                                modifiers: binding.modifiers,
                            });
                            send_chord_down(binding);
                        }
                    }
                }
            }
            clear_buffered_keys();
        }
    }

    unsafe fn maybe_activate_space_layer(event_time: Dword) {
        let waiting_for_hold = unsafe { SPACE_HELD && !SPACE_BLOCKED && !SPACE_LAYER_ACTIVE };
        if !waiting_for_hold {
            return;
        }
        let held_ms = event_time.wrapping_sub(unsafe { SPACE_DOWN_TIME });
        if held_ms >= SPACE_HOLD_DELAY_MS.load(Ordering::Relaxed) {
            unsafe {
                activate_space_layer();
            }
        }
    }

    fn is_modifier_key(vk: u32) -> bool {
        matches!(vk, 0x10 | 0x11 | 0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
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

        if vk == VK_SPACE {
            if down {
                let new_press = !unsafe { SPACE_HELD };
                if !ENABLED.load(Ordering::Relaxed) && new_press {
                    return unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) };
                }
                unsafe {
                    if new_press {
                        SPACE_USED = false;
                        SPACE_BLOCKED = false;
                        SPACE_LAYER_ACTIVE = false;
                        SPACE_DOWN_TIME = event.time;
                        clear_buffered_keys();
                    }
                    SPACE_HELD = true;
                }
                if new_press {
                    let hold_delay = SPACE_HOLD_DELAY_MS.load(Ordering::Relaxed);
                    if hold_delay == 0 {
                        unsafe {
                            activate_space_layer();
                        }
                    } else {
                        unsafe {
                            start_space_hold_timer(hold_delay);
                        }
                    }
                }
            } else {
                let was_held = unsafe { SPACE_HELD };
                if !was_held {
                    return unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) };
                }
                unsafe {
                    maybe_activate_space_layer(event.time);
                    if SPACE_BLOCKED {
                        send_key(VK_SPACE, true);
                    } else if !SPACE_LAYER_ACTIVE && BUFFERED_KEY_EVENT_COUNT > 0 {
                        replay_buffered_keys_as_typing(None);
                        send_key(VK_SPACE, true);
                    } else if !SPACE_USED {
                        send_key(VK_SPACE, false);
                        send_key(VK_SPACE, true);
                    }
                    kill_space_hold_timer();
                    SPACE_HELD = false;
                    SPACE_USED = false;
                    SPACE_BLOCKED = false;
                    SPACE_LAYER_ACTIVE = false;
                    clear_buffered_keys();
                }
            }
            return 1;
        }

        let index = vk as usize;
        if up
            && unsafe { SPACE_HELD && !SPACE_BLOCKED && !SPACE_LAYER_ACTIVE && PENDING_KEYS[index] }
        {
            let buffered = unsafe { buffer_key_event(vk, true, None) };
            if !buffered {
                unsafe {
                    replay_buffered_keys_as_typing(Some(BufferedKeyEvent { vk, key_up: true }));
                }
                return 1;
            }
            unsafe {
                maybe_activate_space_layer(event.time);
            }
            return 1;
        }

        unsafe {
            maybe_activate_space_layer(event.time);
        }
        if unsafe { SPACE_BLOCKED } {
            return unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) };
        }

        if down {
            if unsafe { SPACE_HELD && !SPACE_LAYER_ACTIVE && PENDING_KEYS[index] } {
                let buffered = unsafe { buffer_key_event(vk, false, None) };
                if !buffered {
                    unsafe {
                        replay_buffered_keys_as_typing(Some(BufferedKeyEvent {
                            vk,
                            key_up: false,
                        }));
                    }
                    return 1;
                }
                return 1;
            }

            let prior = unsafe { HELD_OUTPUTS[index] };
            if let Some(prior) = prior {
                unsafe {
                    send_key(prior.output, false);
                }
                return 1;
            }
            if unsafe { SPACE_HELD && !SPACE_BLOCKED } {
                let binding = if ENABLED.load(Ordering::Relaxed) {
                    mapping_store()
                        .read()
                        .ok()
                        .and_then(|map| map.get(&vk).copied())
                } else {
                    None
                };
                if let Some(binding) = binding {
                    if unsafe { SPACE_LAYER_ACTIVE } {
                        unsafe {
                            SPACE_USED = true;
                            HELD_OUTPUTS[index] = Some(HeldOutput {
                                output: binding.output,
                                modifiers: binding.modifiers,
                            });
                            send_chord_down(binding);
                        }
                    } else {
                        let buffered = unsafe { buffer_key_event(vk, false, Some(binding)) };
                        if !buffered {
                            unsafe {
                                replay_buffered_keys_as_typing(Some(BufferedKeyEvent {
                                    vk,
                                    key_up: false,
                                }));
                            }
                            return 1;
                        }
                    }
                    return 1;
                } else if !is_modifier_key(vk) && !unsafe { SPACE_USED } {
                    unsafe {
                        replay_buffered_keys_as_typing(Some(BufferedKeyEvent {
                            vk,
                            key_up: false,
                        }));
                    }
                    return 1;
                }
            }
        } else {
            let output = unsafe {
                let output = HELD_OUTPUTS[index];
                HELD_OUTPUTS[index] = None;
                output
            };
            if let Some(output) = output {
                unsafe {
                    send_chord_up(output);
                }
                return 1;
            }
        }

        unsafe { CallNextHookEx(null_mut(), code, w_param, l_param) }
    }

    fn show_main_window() {
        if let Some(context) = GUI_CONTEXT.get() {
            context.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            context.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            context.send_viewport_cmd(egui::ViewportCommand::Focus);
            context.request_repaint();
        }
    }

    fn exit_application() {
        EXIT_REQUESTED.store(true, Ordering::Relaxed);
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
            DestroyMenu(menu);
        }
        match command {
            MENU_SHOW => show_main_window(),
            MENU_EXIT => exit_application(),
            _ => {}
        }
    }

    unsafe extern "system" fn tray_window_proc(
        hwnd: HWND,
        message: u32,
        _w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        let active_timer_id = unsafe { ACTIVE_SPACE_HOLD_TIMER_ID };
        if message == WM_TIMER && active_timer_id != 0 && _w_param == active_timer_id {
            unsafe {
                KillTimer(hwnd, active_timer_id);
                ACTIVE_SPACE_HOLD_TIMER_ID = 0;
                activate_space_layer();
            }
            return 0;
        }
        if message == TRAY_MESSAGE {
            match l_param as u32 & 0xffff {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT => show_main_window(),
                WM_RBUTTONUP | WM_CONTEXTMENU => unsafe { show_tray_menu(hwnd) },
                _ => {}
            }
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, message, _w_param, l_param) }
    }

    struct TrayHost {
        hwnd: HWND,
        data: NOTIFYICONDATAW,
        icon: HICON,
    }

    impl TrayHost {
        fn install() -> Result<Self, String> {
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
                TRAY_TIMER_HWND = hwnd;
            }
            Ok(Self { hwnd, data, icon })
        }
    }

    impl Drop for TrayHost {
        fn drop(&mut self) {
            unsafe {
                kill_space_hold_timer();
                TRAY_TIMER_HWND = null_mut();
                Shell_NotifyIconW(NIM_DELETE, &self.data);
                DestroyWindow(self.hwnd);
                DestroyIcon(self.icon);
            }
        }
    }

    struct HookGuard(Hhook);

    struct InstanceMutex(HANDLE);

    impl InstanceMutex {
        fn acquire() -> Result<Option<Self>, String> {
            let name: Vec<u16> = "Local\\RustSpace.SingleInstance\0".encode_utf16().collect();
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
            // SAFETY: this guard owns the hook and all hook state is confined to
            // the thread that owns the UI event loop.
            unsafe {
                kill_space_hold_timer();
                for index in 0..256 {
                    let held = HELD_OUTPUTS[index];
                    HELD_OUTPUTS[index] = None;
                    if let Some(held) = held {
                        send_chord_up(held);
                    }
                }
                if SPACE_HELD {
                    if SPACE_BLOCKED {
                        send_key(VK_SPACE, true);
                    } else if BUFFERED_KEY_EVENT_COUNT > 0 && !SPACE_LAYER_ACTIVE {
                        replay_buffered_keys_as_typing(None);
                        send_key(VK_SPACE, true);
                    } else if !SPACE_USED {
                        send_key(VK_SPACE, false);
                        send_key(VK_SPACE, true);
                    }
                }
                SPACE_HELD = false;
                SPACE_USED = false;
                SPACE_BLOCKED = false;
                SPACE_LAYER_ACTIVE = false;
                clear_buffered_keys();
                UnhookWindowsHookEx(self.0);
            }
        }
    }

    pub fn run() -> Result<(), String> {
        let app_user_model_id: Vec<u16> = "CutByPham.RustSpace\0".encode_utf16().collect();
        // SAFETY: the app ID is a stable, null-terminated UTF-16 string.
        unsafe {
            SetCurrentProcessExplicitAppUserModelID(app_user_model_id.as_ptr());
        }
        let _instance_mutex = match InstanceMutex::acquire()? {
            Some(mutex) => mutex,
            None if std::env::args().any(|arg| arg == "--background") => return Ok(()),
            None => {
                return Err(
                    "RustSpace is already running. Open it from the notification area.".into(),
                );
            }
        };
        let (settings, mut notice) = load_settings();
        if let Err(error) = set_start_with_windows(settings.start_with_windows) {
            notice = Some(error);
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
        let _hook_guard = HookGuard(hook);

        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([700.0, 620.0])
                .with_resizable(false)
                .with_icon(Arc::new(
                    eframe::icon_data::from_png_bytes(include_bytes!("../assets/rustspace.png"))
                        .expect("embedded RustSpace icon is valid PNG"),
                ))
                .with_visible(!std::env::args().any(|arg| arg == "--background")),
            ..Default::default()
        };
        eframe::run_native(
            "RustSpace",
            options,
            Box::new(move |creation_context| {
                let _ = GUI_CONTEXT.set(creation_context.egui_ctx.clone());
                Ok(Box::new(RustSpaceApp::new(settings, notice)))
            }),
        )
        .map_err(|error| format!("Could not open RustSpace settings: {error}"))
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
