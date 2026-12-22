// Native Windows Global Hotkey Registry & Custom Shortcut Launcher
// Supports opening websites, launching apps, switching display resolution/aspect ratio,
// cycling/selecting audio output devices, muting, and toggling the Island via Win32 RegisterHotKey.

use crate::config::CustomShortcut;
use crate::display::{classify_aspect, DisplayMode, DisplayScaling, MonitorDisplay};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, ShellExecuteW, FOS_FILEMUSTEXIST, FOS_NOCHANGEDIR,
    FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const HOTKEY_ID_BASE: i32 = 0x200;

/// Returns true if `vk` is a bare modifier key (Ctrl/Alt/Shift/Win) that cannot be the trigger key alone.
pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5 | 0x5B | 0x5C
    )
}

/// Converts a Win32 virtual-key code into a crisp human-readable key label.
pub fn vk_to_name(vk: u32) -> Option<String> {
    match vk {
        0x41..=0x5A => Some(((vk as u8) as char).to_string()),
        0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        0x70..=0x7B => Some(format!("F{}", vk - 0x70 + 1)),
        0x20 => Some("Space".to_string()),
        0x09 => Some("Tab".to_string()),
        0x0D => Some("Enter".to_string()),
        0x2D => Some("Ins".to_string()),
        0x2E => Some("Del".to_string()),
        0x24 => Some("Home".to_string()),
        0x23 => Some("End".to_string()),
        0x21 => Some("PgUp".to_string()),
        0x22 => Some("PgDn".to_string()),
        0x25 => Some("Left".to_string()),
        0x26 => Some("Up".to_string()),
        0x27 => Some("Right".to_string()),
        0x28 => Some("Down".to_string()),
        0xBD => Some("-".to_string()),
        0xBB => Some("=".to_string()),
        0xDB => Some("[".to_string()),
        0xDD => Some("]".to_string()),
        0xBA => Some(";".to_string()),
        0xDE => Some("'".to_string()),
        0xBC => Some(",".to_string()),
        0xBE => Some(".".to_string()),
        0xBF => Some("/".to_string()),
        0xC0 => Some("`".to_string()),
        _ => None,
    }
}

/// Parses a single key token into a Win32 virtual-key code.
pub fn name_to_vk(token: &str) -> Option<u32> {
    let t = token.trim();
    if t.len() == 1 {
        let b = t.as_bytes()[0].to_ascii_uppercase();
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(b as u32);
        }
        return match b {
            b'-' => Some(0xBD),
            b'=' => Some(0xBB),
            b'[' => Some(0xDB),
            b']' => Some(0xDD),
            b';' => Some(0xBA),
            b'\'' => Some(0xDE),
            b',' => Some(0xBC),
            b'.' => Some(0xBE),
            b'/' => Some(0xBF),
            b'`' => Some(0xC0),
            _ => None,
        };
    }
    let up = t.to_ascii_uppercase();
    if let Some(rest) = up.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(0x70 + (n - 1));
            }
        }
    }
    match up.as_str() {
        "SPACE" => Some(0x20),
        "TAB" => Some(0x09),
        "ENTER" | "RETURN" => Some(0x0D),
        "INS" | "INSERT" => Some(0x2D),
        "DEL" | "DELETE" => Some(0x2E),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PGUP" | "PAGEUP" => Some(0x21),
        "PGDN" | "PAGEDOWN" => Some(0x22),
        "LEFT" => Some(0x25),
        "UP" => Some(0x26),
        "RIGHT" => Some(0x27),
        "DOWN" => Some(0x28),
        _ => None,
    }
}

/// Formats a live key combination into canonical string form (e.g. `"Ctrl+Alt+Y"`).
/// Requires at least one modifier (Ctrl, Alt, Shift, Win) unless using a Function key (`F1`–`F12`).
pub fn format_hotkey_from_vk(
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    vk: u32,
) -> Option<String> {
    if is_modifier_vk(vk) {
        return None;
    }
    let key_name = vk_to_name(vk)?;
    let is_fn_key = (0x70..=0x7B).contains(&vk);
    if !ctrl && !alt && !shift && !win && !is_fn_key {
        return None;
    }
    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    if win {
        parts.push("Win");
    }
    parts.push(&key_name);
    Some(parts.join("+"))
}

/// Parses a hotkey string such as `"Ctrl+Alt+Y"` into Win32 `(fsModifiers, vk)`.
pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut mods = MOD_NOREPEAT.0;
    let mut has_mod = false;
    let mut vk: Option<u32> = None;

    for raw_part in trimmed.split('+') {
        let p = raw_part.trim();
        if p.is_empty() {
            continue;
        }
        match p.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => {
                mods |= MOD_CONTROL.0;
                has_mod = true;
            }
            "ALT" => {
                mods |= MOD_ALT.0;
                has_mod = true;
            }
            "SHIFT" => {
                mods |= MOD_SHIFT.0;
                has_mod = true;
            }
            "WIN" | "SUPER" | "CMD" => {
                mods |= MOD_WIN.0;
                has_mod = true;
            }
            _ => {
                vk = name_to_vk(p);
            }
        }
    }

    let key = vk?;
    let is_fn_key = (0x70..=0x7B).contains(&key);
    if !has_mod && !is_fn_key {
        return None;
    }
    Some((mods, key))
}

/// Normalizes a website URL input so users can type either `"youtube.com"` or `"https://youtube.com"`.
pub fn normalize_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://")
        || trimmed.to_ascii_lowercase().starts_with("ms-settings:")
        || trimmed.to_ascii_lowercase().starts_with("mailto:")
    {
        Some(trimmed.to_string())
    } else {
        Some(format!("https://{trimmed}"))
    }
}

/// Launches a website URL, executable, `.lnk` shortcut, or shell URI via Win32 `ShellExecuteW`.
pub fn launch_target(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Empty shortcut target".to_string());
    }
    let wide: Vec<u16> = OsStr::new(trimmed)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let rc = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (rc.0 as isize) <= 32 {
            return Err(format!("Failed to launch '{trimmed}'"));
        }
    }
    Ok(())
}

/// Resolves a `SwitchDisplay` shortcut against real detected monitors so presets like
/// "4:3 Stretched" or "16:9 Native" automatically adapt to 1080p, 1440p, or 4K displays!
pub fn resolve_display_mode_for_shortcut(
    monitors: &[MonitorDisplay],
    device_name: &str,
    width: u32,
    height: u32,
    hz: u32,
    scaling_str: &str,
) -> Option<(String, DisplayMode)> {
    let mon = if !device_name.is_empty() {
        monitors
            .iter()
            .find(|m| m.device_name.eq_ignore_ascii_case(device_name))
            .or_else(|| monitors.first())?
    } else {
        monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| monitors.first())?
    };

    let scaling = DisplayScaling::from_str_code(scaling_str);

    // 0×0 means "Native resolution at highest refresh rate"
    if width == 0 || height == 0 {
        let mode = DisplayMode {
            scaling: DisplayScaling::Default,
            ..mon.native
        };
        return Some((mon.device_name.clone(), mode));
    }

    // 1. Exact resolution match on this monitor
    let mut matching_hz: Vec<u32> = mon
        .modes
        .iter()
        .filter(|m| m.width == width && m.height == height)
        .map(|m| m.hz)
        .collect();
    if !matching_hz.is_empty() {
        matching_hz.sort_unstable_by(|a, b| b.cmp(a));
        let chosen_hz = if hz > 0 && matching_hz.contains(&hz) {
            hz
        } else if matching_hz.contains(&mon.native.hz) {
            mon.native.hz
        } else {
            matching_hz[0]
        };
        return Some((
            mon.device_name.clone(),
            DisplayMode {
                width,
                height,
                hz: chosen_hz,
                scaling,
            },
        ));
    }

    // 2. Smart aspect-ratio fallback (e.g. 1440×1080 shortcut on a 2560×1440 monitor picks 1920×1440 4:3)
    let want_aspect = classify_aspect(width, height);
    let best_aspect = mon
        .modes
        .iter()
        .filter(|m| m.aspect_filter() == want_aspect)
        .max_by(|a, b| {
            let pa = a.width as u64 * a.height as u64;
            let pb = b.width as u64 * b.height as u64;
            pa.cmp(&pb).then_with(|| a.hz.cmp(&b.hz))
        })
        .copied();
    if let Some(mut m) = best_aspect {
        m.scaling = scaling;
        return Some((mon.device_name.clone(), m));
    }

    // 3. Fallback directly to requested dimensions with monitor's native Hz
    Some((
        mon.device_name.clone(),
        DisplayMode {
            width,
            height,
            hz: if hz > 0 { hz } else { mon.native.hz },
            scaling,
        },
    ))
}

/// Manages OS-level global hotkeys bound to our main Island `HWND` with 0% idle CPU.
#[derive(Default)]
pub struct HotkeyRegistry {
    registered: Vec<(i32, String)>,
    pub failed_ids: Vec<String>,
}

impl HotkeyRegistry {
    pub fn sync(&mut self, hwnd: HWND, shortcuts: &[CustomShortcut]) {
        self.unregister_all(hwnd);
        self.failed_ids.clear();

        let mut next_id = HOTKEY_ID_BASE;
        for sc in shortcuts {
            if !sc.enabled || sc.hotkey.trim().is_empty() {
                continue;
            }
            let Some((mods, vk)) = parse_hotkey(&sc.hotkey) else {
                continue;
            };
            let id = next_id;
            next_id += 1;
            let ok = unsafe { RegisterHotKey(hwnd, id, HOT_KEY_MODIFIERS(mods), vk).is_ok() };
            if ok {
                self.registered.push((id, sc.id.clone()));
            } else {
                self.failed_ids.push(sc.id.clone());
            }
        }
    }

    pub fn shortcut_id_for(&self, hotkey_id: i32) -> Option<&str> {
        self.registered
            .iter()
            .find(|(id, _)| *id == hotkey_id)
            .map(|(_, sid)| sid.as_str())
    }

    pub fn unregister_all(&mut self, hwnd: HWND) {
        for (id, _) in self.registered.drain(..) {
            unsafe {
                let _ = UnregisterHotKey(hwnd, id);
            }
        }
    }
}

/// Opens the native Windows File Open dialog to pick an executable (`.exe`) or shortcut (`.lnk`).
pub fn browse_app_file(owner: HWND) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let _ = dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR);
        let filters = [
            COMDLG_FILTERSPEC {
                pszName: w!("Applications (*.exe;*.lnk;*.bat;*.cmd)"),
                pszSpec: w!("*.exe;*.lnk;*.bat;*.cmd"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("All Files (*.*)"),
                pszSpec: w!("*.*"),
            },
        ];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetFileTypeIndex(1);
        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        path
    }
}

/// Reads plain UTF-16 text from the Windows clipboard (`CF_UNICODETEXT = 13`) for `Ctrl+V` paste.
pub fn read_clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let mut out = None;
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT) {
            let hglobal = windows::Win32::Foundation::HGLOBAL(handle.0);
            let ptr = GlobalLock(hglobal) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 512 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice)
                    .replace(['\r', '\n'], "")
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    out = Some(text);
                }
                let _ = GlobalUnlock(hglobal);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_parse_and_format_roundtrip() {
        let (mods, vk) = parse_hotkey("Ctrl+Alt+Y").expect("parse Ctrl+Alt+Y");
        assert_ne!(mods & MOD_CONTROL.0, 0);
        assert_ne!(mods & MOD_ALT.0, 0);
        assert_eq!(vk, b'Y' as u32);
        assert_eq!(
            format_hotkey_from_vk(true, true, false, false, vk).as_deref(),
            Some("Ctrl+Alt+Y")
        );

        let (m2, vk2) = parse_hotkey("Ctrl+Shift+F9").expect("parse Ctrl+Shift+F9");
        assert_ne!(m2 & MOD_CONTROL.0, 0);
        assert_ne!(m2 & MOD_SHIFT.0, 0);
        assert_eq!(vk2, 0x78);

        // Bare non-function keys without modifier must be rejected
        assert!(parse_hotkey("A").is_none());
        assert!(format_hotkey_from_vk(false, false, false, false, b'A' as u32).is_none());
        // Function keys alone are allowed
        assert!(parse_hotkey("F10").is_some());
    }

    #[test]
    fn url_normalization_adds_https_when_missing() {
        assert_eq!(
            normalize_url("youtube.com").as_deref(),
            Some("https://youtube.com")
        );
        assert_eq!(
            normalize_url("https://github.com").as_deref(),
            Some("https://github.com")
        );
        assert_eq!(
            normalize_url("ms-settings:display").as_deref(),
            Some("ms-settings:display")
        );
        assert!(normalize_url("   ").is_none());
    }
}
