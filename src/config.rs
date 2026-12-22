use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickApp {
    pub id: String,
    pub name: String,
    pub target: String,
    pub icon: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayPresetConfig {
    pub device_name: String,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    #[serde(default = "default_scaling_str")]
    pub scaling: String, // "default" | "stretch" | "center"
}

fn default_scaling_str() -> String {
    "default".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ShortcutAction {
    OpenUrl {
        url: String,
    },
    LaunchApp {
        path: String,
    },
    SwitchDisplay {
        #[serde(default)]
        device_name: String, // empty = primary monitor
        width: u32,          // 0 = native resolution
        height: u32,         // 0 = native resolution
        #[serde(default)]
        hz: u32,             // 0 = highest available Hz
        #[serde(default = "default_scaling_str")]
        scaling: String,     // "default" | "stretch" | "center"
    },
    SwitchAudioDevice {
        #[serde(default)]
        device_name_hint: String, // empty = cycle to next output device
    },
    ToggleMute,
    ToggleIsland,
}

impl ShortcutAction {
    pub fn kind_code(&self) -> &'static str {
        match self {
            Self::OpenUrl { .. } => "url",
            Self::LaunchApp { .. } => "app",
            Self::SwitchDisplay { .. } => "display",
            Self::SwitchAudioDevice { .. } => "audio",
            Self::ToggleMute => "mute",
            Self::ToggleIsland => "island",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomShortcut {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub hotkey: String, // e.g. "Ctrl+Alt+Y", empty = quick-click only
    pub action: ShortcutAction,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

pub fn default_shortcuts() -> Vec<CustomShortcut> {
    vec![
        CustomShortcut {
            id: "yt-web".to_string(),
            name: "YouTube".to_string(),
            hotkey: "Ctrl+Alt+Y".to_string(),
            action: ShortcutAction::OpenUrl {
                url: "https://www.youtube.com".to_string(),
            },
            enabled: true,
        },
        CustomShortcut {
            id: "terminal-app".to_string(),
            name: "Terminal".to_string(),
            hotkey: "Ctrl+Alt+T".to_string(),
            action: ShortcutAction::LaunchApp {
                path: "wt.exe".to_string(),
            },
            enabled: true,
        },
        CustomShortcut {
            id: "disp-4x3".to_string(),
            name: "4:3 Stretched".to_string(),
            hotkey: "Ctrl+Alt+4".to_string(),
            action: ShortcutAction::SwitchDisplay {
                device_name: String::new(),
                width: 1440,
                height: 1080,
                hz: 0,
                scaling: "stretch".to_string(),
            },
            enabled: true,
        },
        CustomShortcut {
            id: "disp-native".to_string(),
            name: "16:9 Native".to_string(),
            hotkey: "Ctrl+Alt+9".to_string(),
            action: ShortcutAction::SwitchDisplay {
                device_name: String::new(),
                width: 0,
                height: 0,
                hz: 0,
                scaling: "default".to_string(),
            },
            enabled: true,
        },
        CustomShortcut {
            id: "audio-cycle".to_string(),
            name: "Switch Audio".to_string(),
            hotkey: "Ctrl+Alt+A".to_string(),
            action: ShortcutAction::SwitchAudioDevice {
                device_name_hint: String::new(),
            },
            enabled: true,
        },
    ]
}

const CURRENT_CONFIG_VERSION: u32 = 2;

fn default_legacy_config_version() -> u32 {
    0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    #[serde(default = "default_legacy_config_version")]
    pub config_version: u32,
    pub glass_preset: String,       // "liquid" | "frosted" | "smoked" | "crystal"
    pub glass_opacity: f32,         // 0.20..0.88
    pub specular_intensity: f32,    // 0.0..1.0
    pub shadow_intensity: f32,      // 0.0..1.0 (0.0 = Off)
    pub accent_color: String,       // hex color
    pub dock_position: String,      // "taskbar-left" | "top-center" | "top-left" | "top-right" | "custom"
    pub top_offset: i32,            // 0..60
    pub horizontal_offset: i32,     // -300..300
    pub custom_x: i32,              // legacy primary-monitor DIP anchor X (-1 = unset)
    pub custom_y: i32,              // legacy primary-monitor DIP anchor Y (-1 = unset)
    pub custom_screen_x: Option<i32>, // multi-monitor virtual-screen physical anchor X (supports negative coords)
    pub custom_screen_y: Option<i32>, // multi-monitor virtual-screen physical anchor Y (supports negative coords)
    pub monitor_anchor_x: Option<i32>, // virtual-screen physical X identifying the target monitor for presets
    pub monitor_anchor_y: Option<i32>, // virtual-screen physical Y identifying the target monitor for presets
    pub scale: f32,                 // 0.85..1.25
    pub hover_to_open: bool,        // auto-expand on hover
    pub hover_open_delay_ms: u32,   // 0..1000
    pub instant_collapse: bool,     // collapse immediately when cursor leaves border
    pub auto_collapse_ms: u32,      // 0..12000 (used when instant_collapse is false)
    pub clock_24h: bool,
    pub show_clock: bool,
    pub show_battery: bool,
    pub show_sys_stats: bool,
    pub show_media_in_idle: bool,
    pub web_browsing_mode: bool,    // auto-ignore short social/feed video sounds (TikTok, Reels, Threads, Shorts)
    pub show_lyrics: bool,          // show live synced lyrics in collapsed pill (hides EQ & right widgets)
    pub lyrics_show_icon: bool,     // show album art circle on left of lyric pill (false = pure centered lyrics)
    pub lyrics_idle_lines: u8,      // 1..=3 lines visible in collapsed lyric pill
    pub lyrics_dynamic_width: bool,   // true = spring-stretch pill width to each sentence; false = fixed per-song width
    pub lyrics_align: String,         // "left" | "center" | "right"
    pub lyrics_transition: String,    // "fade" | "slide" | "wipe" | "karaoke" | "none" (1-line compact mode)
    pub lyrics_transition_speed: f32, // 0.3..2.5 (1.0 = normal ~320ms, <1 slower, >1 snappier)
    pub lyrics_offset_secs: f32,      // -60.0..60.0s wired/default sync offset (+delays lyrics, -advances)
    pub lyrics_bt_offset_secs: f32,   // -60.0..60.0s automatic Bluetooth output sync offset
    pub auto_bt_lyrics_offset: bool,  // switch offset automatically when default output is Bluetooth
    pub song_lyrics_offsets: BTreeMap<String, f32>, // per-track saved fine-tune offset ("yt:<videoId>" or "title|artist")
    pub visualizer_style: String,     // "bars" (WASAPI FFT) | "pulse" (beat orb) | "classic" (lightweight sine)
    pub progress_style: String,       // "wavy" | "slim"
    pub island_shape: String,         // "pill" | "notch" (flush top bezel)
    pub ctrl_click_through: bool,     // hold Ctrl while hovering to pass clicks through Island
    pub show_system_huds: bool,       // CapsLock/NumLock, laptop brightness, USB/Bluetooth device HUDs
    pub lock_position: bool,          // lock Island position in place (prevent accidental drag-move)
    pub auto_hide_edge: bool,         // auto-tuck pill into top screen edge when idle, reveal on hover
    pub magnetic_snap: bool,          // magnetically snap pill to top-center/corners/edges while dragging
    pub pinned_files: Vec<String>,    // persisted File Drop Shelf references (never copied/moved)
    pub show_volume_hud: bool,
    pub ambient_glow: bool,
    pub enable_island: bool,
    pub enable_dock: bool,
    pub dock_bottom_offset: i32,    // 4..64
    pub dock_icon_size: u32,        // 32..64
    pub dock_magnification: f32,    // 1.0..1.55
    pub dock_show_running_apps: bool,
    pub dock_show_dynamic_pill: bool,
    pub auto_hide_win_taskbar: bool,
    // Performance, Refresh Rate (60Hz-360Hz+), Memory & Crisp Typography
    pub target_fps: u32,            // 0 = Auto (monitor native Hz), or 30..500
    pub hit_test_hz: u32,           // 0 = Auto (monitor native Hz up to 360), or 30..500
    pub uncap_fps: bool,            // true = pass --disable-frame-rate-limit on launch
    pub animation_speed: f32,       // 0.3..2.0 (1.0 = normal, >1 = snappier)
    pub reduce_motion: bool,        // disable spring animations
    pub memory_mode: String,        // "ultra-low" | "balanced" | "performance"
    pub font_family: String,        // "Inter" | "Segoe UI Variable Text" | "Plus Jakarta Sans"
    pub font_scale: f32,            // 0.85..1.35
    pub font_weight: u16,           // 400..700
    pub font_sharpness: String,     // "crisp" | "smooth" | "native"
    pub show_fps_overlay: bool,     // live FPS readout in Studio / idle
    pub fullscreen_auto_hide: bool, // auto-hide when a fullscreen game or video is active
    pub ghost_mode: bool,           // exclude Island from screenshots / screen capture
    pub show_privacy_dots: bool,    // show green (camera) / orange (mic) privacy dots
    pub show_notifications: bool,   // show Dynamic Island popups for IG/FB/Messenger/Windows toasts
    pub notif_duration_ms: u32,     // 2000..15000ms auto-dismiss delay for notifications
    pub start_with_windows: bool,   // launch automatically on Windows login
    pub language: String,           // "en" | "vi" | "zh"
    pub enabled_tabs: Vec<String>,
    pub quick_apps: Vec<QuickApp>,
    // Custom Global Shortcuts (Websites, Apps, Display Ratio, Audio Switch)
    pub shortcuts: Vec<CustomShortcut>,
    // EVKey-style Vietnamese Input Method (IME)
    pub ime_enabled: bool,                  // master toggle for built-in Vietnamese IME hook
    pub ime_vietnamese: bool,               // active typing language: true = VI, false = EN
    pub ime_method: String,                 // "telex" | "vni" | "simple-telex"
    pub ime_modern_tone: bool,              // true = hoà/thuý, false = hòa/thúy
    pub ime_free_tone: bool,                // allow tone & diacritic keys anywhere in word
    pub ime_auto_restore: bool,             // auto-restore invalid Vietnamese / English words
    pub ime_fix_browser: bool,              // fix Chrome/Edge/Electron address bar autocomplete
    pub ime_auto_disable_fullscreen: bool,  // auto-bypass Vietnamese typing in fullscreen games
    pub ime_show_badge: bool,               // show compact VI/EN quick-toggle badge in collapsed pill
    pub ime_hotkey: String,                 // "ctrl-shift" | "alt-z" | "off"
    // Per-Monitor Gaming Display Switcher
    pub display_confirm_revert: bool,       // show 12s Keep/Revert safety bar on resolution switch
    pub display_default_scaling: String,    // "default" | "stretch" | "center"
    pub display_presets: Vec<DisplayPresetConfig>, // user-pinned per-monitor gaming presets
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            glass_preset: "liquid".to_string(),
            glass_opacity: 0.56,
            specular_intensity: 0.72,
            shadow_intensity: 0.52,
            accent_color: "#0A84FF".to_string(),
            dock_position: "top-center".to_string(),
            top_offset: 10,
            horizontal_offset: 0,
            custom_x: -1,
            custom_y: -1,
            custom_screen_x: None,
            custom_screen_y: None,
            monitor_anchor_x: None,
            monitor_anchor_y: None,
            scale: 1.0,
            hover_to_open: true,
            hover_open_delay_ms: 90,
            instant_collapse: false,
            auto_collapse_ms: 2000,
            clock_24h: true,
            show_clock: true,
            show_battery: true,
            show_sys_stats: false,
            show_media_in_idle: true,
            web_browsing_mode: false,
            show_lyrics: true,
            lyrics_show_icon: false,
            lyrics_idle_lines: 1,
            lyrics_dynamic_width: true,
            lyrics_align: "center".to_string(),
            lyrics_transition: "fade".to_string(),
            lyrics_transition_speed: 1.0,
            lyrics_offset_secs: 0.0,
            lyrics_bt_offset_secs: 0.22,
            auto_bt_lyrics_offset: true,
            song_lyrics_offsets: BTreeMap::new(),
            visualizer_style: "bars".to_string(),
            progress_style: "wavy".to_string(),
            island_shape: "pill".to_string(),
            ctrl_click_through: true,
            show_system_huds: true,
            lock_position: false,
            auto_hide_edge: false,
            magnetic_snap: true,
            pinned_files: Vec::new(),
            show_volume_hud: true,
            ambient_glow: true,
            enable_island: true,
            enable_dock: false,
            dock_bottom_offset: 10,
            dock_icon_size: 46,
            dock_magnification: 1.36,
            dock_show_running_apps: true,
            dock_show_dynamic_pill: true,
            auto_hide_win_taskbar: false,
            target_fps: 0,
            hit_test_hz: 0,
            uncap_fps: false,
            animation_speed: 1.0,
            reduce_motion: false,
            memory_mode: "ultra-low".to_string(),
            font_family: "Inter".to_string(),
            font_scale: 1.0,
            font_weight: 500,
            font_sharpness: "crisp".to_string(),
            show_fps_overlay: false,
            fullscreen_auto_hide: true,
            ghost_mode: false,
            show_privacy_dots: true,
            show_notifications: true,
            notif_duration_ms: 5000,
            start_with_windows: false,
            language: "en".to_string(),
            enabled_tabs: vec![
                "media".to_string(),
                "timer".to_string(),
                "apps".to_string(),
                "clipboard".to_string(),
            ],
            quick_apps: vec![
                QuickApp {
                    id: "explorer".to_string(),
                    name: "Files".to_string(),
                    target: "explorer.exe".to_string(),
                    icon: "folder".to_string(),
                    color: "#0A84FF".to_string(),
                },
                QuickApp {
                    id: "terminal".to_string(),
                    name: "Terminal".to_string(),
                    target: "wt.exe".to_string(),
                    icon: "terminal".to_string(),
                    color: "#BF5AF2".to_string(),
                },
                QuickApp {
                    id: "taskmgr".to_string(),
                    name: "Task Mgr".to_string(),
                    target: "taskmgr.exe".to_string(),
                    icon: "activity".to_string(),
                    color: "#30D158".to_string(),
                },
            ],
            shortcuts: default_shortcuts(),
            ime_enabled: false,
            ime_vietnamese: true,
            ime_method: "telex".to_string(),
            ime_modern_tone: true,
            ime_free_tone: true,
            ime_auto_restore: true,
            ime_fix_browser: true,
            ime_auto_disable_fullscreen: true,
            ime_show_badge: true,
            ime_hotkey: "ctrl-shift".to_string(),
            display_confirm_revert: true,
            display_default_scaling: "stretch".to_string(),
            display_presets: Vec::new(),
        }
    }
}

fn config_file_path() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(build_config_file_path)
}

fn build_config_file_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("DynamicRust").join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    // Guard against oversized/corrupted config files (max 256 KB)
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() <= 262_144 {
            if let Ok(content) = fs::read_to_string(path) {
                if let Ok(mut parsed) = serde_json::from_str::<AppConfig>(&content) {
                    if parsed.config_version < CURRENT_CONFIG_VERSION {
                        if parsed.instant_collapse {
                            parsed.instant_collapse = false;
                            if parsed.auto_collapse_ms < 2000 {
                                parsed.auto_collapse_ms = 2000;
                            }
                        } else if parsed.auto_collapse_ms == 120 {
                            parsed.auto_collapse_ms = 2000;
                        }
                        parsed.config_version = CURRENT_CONFIG_VERSION;
                        let _ = save_config(&parsed);
                    }
                    return parsed;
                }
            }
        }
    }
    let default = AppConfig::default();
    let _ = save_config(&default);
    default
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(())
}
