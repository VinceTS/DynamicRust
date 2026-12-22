// Per-Monitor Fast Gaming Display Switcher (Resolution, Aspect Ratio, Refresh Rate & Scaling)
// Native Win32 EnumDisplayDevicesW / EnumDisplaySettingsExW / ChangeDisplaySettingsExW backend,
// plus Linux xrandr backend and cross-platform mode curation & aspect-ratio classifier.

use crate::config::DisplayPresetConfig;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DisplayScaling {
    Default,
    Stretch,
    Center,
}

impl DisplayScaling {
    pub fn from_str_code(s: &str) -> Self {
        match s {
            "stretch" => Self::Stretch,
            "center" => Self::Center,
            _ => Self::Default,
        }
    }

    pub fn as_str_code(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Stretch => "stretch",
            Self::Center => "center",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum AspectFilter {
    All,
    Ratio16x9,
    Ratio4x3,
    Ratio16x10,
    Ratio21x9,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub scaling: DisplayScaling,
}

impl DisplayMode {
    pub fn aspect_label(&self) -> String {
        compute_aspect_label(self.width, self.height)
    }

    pub fn aspect_filter(&self) -> AspectFilter {
        classify_aspect(self.width, self.height)
    }

    pub fn format_summary(&self) -> String {
        format!(
            "{}×{} · {} · {}Hz",
            self.width,
            self.height,
            self.aspect_label(),
            self.hz
        )
    }

    pub fn same_geometry_hz(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height && self.hz == other.hz
    }
}

#[derive(Clone, Debug)]
pub struct MonitorDisplay {
    pub device_name: String,
    pub friendly_name: String,
    pub index: usize,
    pub is_primary: bool,
    pub current: DisplayMode,
    pub native: DisplayMode,
    pub modes: Vec<DisplayMode>,
    pub quick_presets: Vec<DisplayMode>,
}

impl MonitorDisplay {
    /// Available unique refresh rates for the given resolution (or all resolutions if `None`), descending.
    pub fn available_hz_for(&self, res: Option<(u32, u32)>) -> Vec<u32> {
        let mut hz_list: Vec<u32> = self
            .modes
            .iter()
            .filter(|m| res.is_none_or(|(w, h)| m.width == w && m.height == h))
            .map(|m| m.hz)
            .collect();
        hz_list.sort_unstable_by(|a, b| b.cmp(a));
        hz_list.dedup();
        hz_list
    }

    /// Returns unique `(width, height)` modes matching `filter`, picking the highest supported Hz
    /// (or matching `preferred_hz` when available).
    pub fn filtered_modes(&self, filter: AspectFilter, preferred_hz: Option<u32>) -> Vec<DisplayMode> {
        let mut by_res: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for m in &self.modes {
            if filter != AspectFilter::All && m.aspect_filter() != filter {
                continue;
            }
            by_res.entry((m.width, m.height)).or_default().push(m.hz);
        }
        let mut out: Vec<DisplayMode> = Vec::with_capacity(by_res.len());
        for ((w, h), mut hzs) in by_res {
            hzs.sort_unstable_by(|a, b| b.cmp(a));
            let hz = preferred_hz
                .and_then(|p| hzs.iter().copied().find(|&x| x == p))
                .unwrap_or_else(|| hzs[0]);
            out.push(DisplayMode {
                width: w,
                height: h,
                hz,
                scaling: self.current.scaling,
            });
        }
        // Sort by total pixels descending, then width descending
        out.sort_by(|a, b| {
            let pa = a.width as u64 * a.height as u64;
            let pb = b.width as u64 * b.height as u64;
            pb.cmp(&pa).then_with(|| b.width.cmp(&a.width))
        });
        out
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

pub fn classify_aspect(w: u32, h: u32) -> AspectFilter {
    if w == 0 || h == 0 {
        return AspectFilter::Other;
    }
    let ratio = w as f32 / h as f32;
    if (1.72..=1.83).contains(&ratio) {
        AspectFilter::Ratio16x9
    } else if (1.30..=1.37).contains(&ratio) {
        AspectFilter::Ratio4x3
    } else if (1.56..=1.64).contains(&ratio) {
        AspectFilter::Ratio16x10
    } else if (2.28..=2.45).contains(&ratio) {
        AspectFilter::Ratio21x9
    } else {
        AspectFilter::Other
    }
}

pub fn compute_aspect_label(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return "?".to_string();
    }
    let ratio = w as f32 / h as f32;
    if (1.72..=1.83).contains(&ratio) {
        return "16:9".to_string();
    }
    if (1.30..=1.37).contains(&ratio) {
        return "4:3".to_string();
    }
    if (1.56..=1.64).contains(&ratio) {
        return "16:10".to_string();
    }
    if (1.22..=1.28).contains(&ratio) {
        return "5:4".to_string();
    }
    if (2.28..=2.45).contains(&ratio) {
        return "21:9".to_string();
    }
    if (3.45..=3.65).contains(&ratio) {
        return "32:9".to_string();
    }
    let g = gcd(w, h);
    format!("{}:{}", w / g, h / g)
}

fn push_unique_mode(out: &mut Vec<DisplayMode>, m: DisplayMode) {
    if !out.iter().any(|x| x.same_geometry_hz(&m)) {
        out.push(m);
    }
}

/// Curates instant-click gaming presets from a monitor's real supported modes + saved user favorites.
pub fn build_quick_presets(
    device_name: &str,
    native: DisplayMode,
    modes: &[DisplayMode],
    saved_presets: &[DisplayPresetConfig],
) -> Vec<DisplayMode> {
    let mut out: Vec<DisplayMode> = Vec::with_capacity(8);

    // 1. User-saved presets pinned for this monitor come first!
    for sp in saved_presets {
        if sp.device_name.eq_ignore_ascii_case(device_name) || sp.device_name.is_empty() {
            // Only include if the monitor actually supports it (or exact match)
            if modes
                .iter()
                .any(|m| m.width == sp.width && m.height == sp.height && m.hz == sp.hz)
            {
                push_unique_mode(
                    &mut out,
                    DisplayMode {
                        width: sp.width,
                        height: sp.height,
                        hz: sp.hz,
                        scaling: DisplayScaling::from_str_code(&sp.scaling),
                    },
                );
            }
        }
    }

    // 2. Always include native resolution at highest supported Hz
    push_unique_mode(
        &mut out,
        DisplayMode {
            scaling: DisplayScaling::Default,
            ..native
        },
    );

    // Helper: find best (highest Hz, preferring native Hz) supported mode for a target `(w, h)`
    let best_for = |tw: u32, th: u32, scaling: DisplayScaling| -> Option<DisplayMode> {
        let mut matches: Vec<u32> = modes
            .iter()
            .filter(|m| m.width == tw && m.height == th)
            .map(|m| m.hz)
            .collect();
        if matches.is_empty() {
            return None;
        }
        matches.sort_unstable_by(|a, b| b.cmp(a));
        let hz = matches
            .iter()
            .copied()
            .find(|&h| h == native.hz)
            .unwrap_or(matches[0]);
        Some(DisplayMode {
            width: tw,
            height: th,
            hz,
            scaling,
        })
    };

    // 3. Popular competitive FPS 4:3 Stretched presets (CS2 / Valorant / PUBG / Apex)
    let fps_4x3_candidates: &[(u32, u32)] = &[
        (1920, 1440), // 1440p monitor 4:3
        (1440, 1080), // 1080p monitor 4:3
        (1280, 960),  // Classic CS2 pro 4:3
        (1152, 864),
        (1024, 768),
    ];
    let mut added_4x3 = 0usize;
    for &(w, h) in fps_4x3_candidates {
        if w <= native.width && h <= native.height {
            if let Some(m) = best_for(w, h, DisplayScaling::Stretch) {
                push_unique_mode(&mut out, m);
                added_4x3 += 1;
                if added_4x3 >= 2 {
                    break;
                }
            }
        }
    }

    // 4. Popular 16:10 competitive presets (`1728x1080`, `1680x1050`, `1920x1200`)
    let fps_16x10_candidates: &[(u32, u32)] = &[
        (2304, 1440),
        (1728, 1080),
        (1680, 1050),
        (1920, 1200),
        (1440, 900),
    ];
    for &(w, h) in fps_16x10_candidates {
        if w <= native.width && h <= native.height {
            if let Some(m) = best_for(w, h, DisplayScaling::Stretch) {
                push_unique_mode(&mut out, m);
                break;
            }
        }
    }

    // 5. 1080p 16:9 option if native is 1440p/4K, plus 5:4 `1280x1024`
    if native.width > 1920 {
        if let Some(m) = best_for(1920, 1080, DisplayScaling::Default) {
            push_unique_mode(&mut out, m);
        }
    }
    if let Some(m) = best_for(1280, 1024, DisplayScaling::Stretch) {
        if out.len() < 6 {
            push_unique_mode(&mut out, m);
        }
    }

    // 6. If fewer than 4 presets (e.g. uncommon aspect ratio), fill from highest unique supported resolutions
    if out.len() < 4 {
        let mut unique_res: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for m in modes {
            let e = unique_res.entry((m.width, m.height)).or_insert(0);
            if m.hz > *e {
                *e = m.hz;
            }
        }
        let mut sorted: Vec<((u32, u32), u32)> = unique_res.into_iter().collect();
        sorted.sort_by(|a, b| {
            let pa = a.0 .0 as u64 * a.0 .1 as u64;
            let pb = b.0 .0 as u64 * b.0 .1 as u64;
            pb.cmp(&pa)
        });
        for ((w, h), hz) in sorted {
            push_unique_mode(
                &mut out,
                DisplayMode {
                    width: w,
                    height: h,
                    hz,
                    scaling: DisplayScaling::Default,
                },
            );
            if out.len() >= 5 {
                break;
            }
        }
    }

    out.truncate(6);
    out
}

// ---------------------------------------------------------------------------
// Windows Implementation (EnumDisplayDevicesW / EnumDisplaySettingsExW / ChangeDisplaySettingsExW)
// ---------------------------------------------------------------------------
#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::collections::BTreeSet;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, EnumDisplayDevicesW, EnumDisplaySettingsExW, CDS_TEST,
        CDS_UPDATEREGISTRY, DEVMODEW, DEVMODE_DISPLAY_FIXED_OUTPUT, DEVMODE_FIELD_FLAGS,
        DISPLAY_DEVICEW, DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_PRIMARY_DEVICE,
        DISP_CHANGE_SUCCESSFUL, DMDFO_CENTER, DMDFO_DEFAULT, DMDFO_STRETCH, DM_DISPLAYFIXEDOUTPUT,
        DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, EDS_RAWMODE, ENUM_CURRENT_SETTINGS,
        ENUM_DISPLAY_SETTINGS_MODE,
    };

    fn wide_to_string(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end]).trim().to_string()
    }

    fn scaling_from_dm(dm: &DEVMODEW) -> DisplayScaling {
        unsafe {
            let fixed = dm.Anonymous1.Anonymous2.dmDisplayFixedOutput;
            if fixed == DMDFO_STRETCH {
                DisplayScaling::Stretch
            } else if fixed == DMDFO_CENTER {
                DisplayScaling::Center
            } else {
                DisplayScaling::Default
            }
        }
    }

    fn dm_fixed_output(s: DisplayScaling) -> DEVMODE_DISPLAY_FIXED_OUTPUT {
        match s {
            DisplayScaling::Stretch => DMDFO_STRETCH,
            DisplayScaling::Center => DMDFO_CENTER,
            DisplayScaling::Default => DMDFO_DEFAULT,
        }
    }

    pub fn enumerate_monitors(saved_presets: &[DisplayPresetConfig]) -> Vec<MonitorDisplay> {
        let mut monitors = Vec::new();
        let mut dev_idx = 0u32;
        let mut disp_num = 0usize;

        loop {
            let mut dd = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            let ok = unsafe { EnumDisplayDevicesW(PCWSTR::null(), dev_idx, &mut dd, 0).as_bool() };
            if !ok {
                break;
            }
            dev_idx += 1;

            if (dd.StateFlags & DISPLAY_DEVICE_ACTIVE) == 0 {
                continue;
            }
            let device_name = wide_to_string(&dd.DeviceName);
            if device_name.is_empty() {
                continue;
            }
            disp_num += 1;
            let is_primary = (dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;

            // Query attached monitor friendly name (e.g. "Generic PnP Monitor" or vendor name)
            let mut mon_dd = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            let dev_w: Vec<u16> = device_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mon_desc = if unsafe {
                EnumDisplayDevicesW(PCWSTR(dev_w.as_ptr()), 0, &mut mon_dd, 0).as_bool()
            } {
                wide_to_string(&mon_dd.DeviceString)
            } else {
                String::new()
            };
            let friendly_name = if !mon_desc.is_empty()
                && !mon_desc.eq_ignore_ascii_case("Generic PnP Monitor")
                && !mon_desc.eq_ignore_ascii_case("Generic Monitor")
            {
                mon_desc
            } else {
                format!("Display {disp_num}")
            };

            // Current display settings
            let mut cur_dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !unsafe {
                EnumDisplaySettingsExW(
                    PCWSTR(dev_w.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut cur_dm,
                    Default::default(),
                )
                .as_bool()
            } {
                continue;
            }
            let current = DisplayMode {
                width: cur_dm.dmPelsWidth,
                height: cur_dm.dmPelsHeight,
                hz: cur_dm.dmDisplayFrequency.max(30),
                scaling: scaling_from_dm(&cur_dm),
            };

            // Enumerate all supported modes (32-bit preferred, deduplicated by W×H×Hz)
            let mut seen: BTreeSet<(u32, u32, u32)> = BTreeSet::new();
            let mut modes: Vec<DisplayMode> = Vec::new();
            for flags in [Default::default(), EDS_RAWMODE] {
                let mut m_idx = 0u32;
                loop {
                    let mut dm = DEVMODEW {
                        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                        ..Default::default()
                    };
                    let got = unsafe {
                        EnumDisplaySettingsExW(
                            PCWSTR(dev_w.as_ptr()),
                            ENUM_DISPLAY_SETTINGS_MODE(m_idx),
                            &mut dm,
                            flags,
                        )
                        .as_bool()
                    };
                    if !got {
                        break;
                    }
                    m_idx += 1;

                    // Keep crisp 32-bit landscape/standard modes >= 800x600 and >= 30Hz
                    if dm.dmBitsPerPel < 32
                        || dm.dmPelsWidth < 800
                        || dm.dmPelsHeight < 600
                        || !(30..=1000).contains(&dm.dmDisplayFrequency)
                    {
                        continue;
                    }
                    let key = (dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency);
                    if seen.insert(key) {
                        modes.push(DisplayMode {
                            width: key.0,
                            height: key.1,
                            hz: key.2,
                            scaling: DisplayScaling::Default,
                        });
                    }
                }
                if !modes.is_empty() {
                    break;
                }
            }

            if !modes.iter().any(|m| m.same_geometry_hz(&current)) {
                modes.push(current);
            }

            modes.sort_by(|a, b| {
                let pa = a.width as u64 * a.height as u64;
                let pb = b.width as u64 * b.height as u64;
                pb.cmp(&pa)
                    .then_with(|| b.width.cmp(&a.width))
                    .then_with(|| b.hz.cmp(&a.hz))
            });

            let native = modes.first().copied().unwrap_or(current);
            let quick_presets = build_quick_presets(&device_name, native, &modes, saved_presets);

            monitors.push(MonitorDisplay {
                device_name,
                friendly_name,
                index: disp_num,
                is_primary,
                current,
                native,
                modes,
                quick_presets,
            });
        }

        // Primary monitor first, then by index
        monitors.sort_by(|a, b| b.is_primary.cmp(&a.is_primary).then_with(|| a.index.cmp(&b.index)));
        for (i, m) in monitors.iter_mut().enumerate() {
            m.index = i + 1;
        }
        monitors
    }

    pub fn apply_mode(device_name: &str, mode: DisplayMode) -> Result<(), String> {
        let dev_w: Vec<u16> = device_name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if !unsafe {
            EnumDisplaySettingsExW(
                PCWSTR(dev_w.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
                Default::default(),
            )
            .as_bool()
        } {
            return Err("Failed to query current display settings".to_string());
        }

        dm.dmPelsWidth = mode.width;
        dm.dmPelsHeight = mode.height;
        dm.dmDisplayFrequency = mode.hz;
        let base_fields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;

        // Try WITH DM_DISPLAYFIXEDOUTPUT first when Stretch/Center is requested;
        // fall back cleanly to base_fields if the GPU driver rejects fixed-output flags on native res.
        let try_with_scaling = mode.scaling != DisplayScaling::Default;
        if try_with_scaling {
            dm.dmFields = DEVMODE_FIELD_FLAGS(base_fields.0 | DM_DISPLAYFIXEDOUTPUT.0);
            dm.Anonymous1.Anonymous2.dmDisplayFixedOutput = dm_fixed_output(mode.scaling);
            let test_rc = unsafe {
                ChangeDisplaySettingsExW(
                    PCWSTR(dev_w.as_ptr()),
                    Some(&dm),
                    None,
                    CDS_TEST,
                    None,
                )
            };
            if test_rc == DISP_CHANGE_SUCCESSFUL {
                let rc = unsafe {
                    ChangeDisplaySettingsExW(
                        PCWSTR(dev_w.as_ptr()),
                        Some(&dm),
                        None,
                        CDS_UPDATEREGISTRY,
                        None,
                    )
                };
                if rc == DISP_CHANGE_SUCCESSFUL {
                    return Ok(());
                }
            }
        }

        // Standard apply (without fixed-output flag override)
        dm.dmFields = base_fields;
        let test_rc = unsafe {
            ChangeDisplaySettingsExW(
                PCWSTR(dev_w.as_ptr()),
                Some(&dm),
                None,
                CDS_TEST,
                None,
            )
        };
        if test_rc != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "Display mode {}×{}@{}Hz not supported (code {})",
                mode.width, mode.height, mode.hz, test_rc.0
            ));
        }

        let rc = unsafe {
            ChangeDisplaySettingsExW(
                PCWSTR(dev_w.as_ptr()),
                Some(&dm),
                None,
                CDS_UPDATEREGISTRY,
                None,
            )
        };
        if rc == DISP_CHANGE_SUCCESSFUL {
            Ok(())
        } else {
            Err(format!("ChangeDisplaySettingsExW failed (code {})", rc.0))
        }
    }
}

// ---------------------------------------------------------------------------
// Linux Implementation (xrandr)
// ---------------------------------------------------------------------------
#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::process::Command;

    pub fn enumerate_monitors(saved_presets: &[DisplayPresetConfig]) -> Vec<MonitorDisplay> {
        let Ok(out) = Command::new("xrandr").arg("--query").output() else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&out.stdout);
        parse_xrandr_output(&text, saved_presets)
    }

    pub fn parse_xrandr_output(
        text: &str,
        saved_presets: &[DisplayPresetConfig],
    ) -> Vec<MonitorDisplay> {
        let mut monitors = Vec::new();
        let mut cur_name: Option<String> = None;
        let mut cur_primary = false;
        let mut cur_modes: Vec<DisplayMode> = Vec::new();
        let mut cur_active: Option<DisplayMode> = None;

        let flush = |monitors: &mut Vec<MonitorDisplay>,
                     name_opt: &mut Option<String>,
                     primary: bool,
                     active: &mut Option<DisplayMode>,
                     modes: &mut Vec<DisplayMode>| {
            let Some(dev) = name_opt.take() else {
                return;
            };
            if modes.is_empty() {
                return;
            }
            modes.sort_by(|a, b| {
                let pa = a.width as u64 * a.height as u64;
                let pb = b.width as u64 * b.height as u64;
                pb.cmp(&pa)
                    .then_with(|| b.width.cmp(&a.width))
                    .then_with(|| b.hz.cmp(&a.hz))
            });
            let native = modes[0];
            let current = active.take().unwrap_or(native);
            let idx = monitors.len() + 1;
            let quick_presets = build_quick_presets(&dev, native, modes, saved_presets);
            monitors.push(MonitorDisplay {
                friendly_name: format!("Display {idx} ({dev})"),
                device_name: dev,
                index: idx,
                is_primary: primary,
                current,
                native,
                modes: std::mem::take(modes),
                quick_presets,
            });
        };

        for line in text.lines() {
            if line.contains(" connected") {
                flush(
                    &mut monitors,
                    &mut cur_name,
                    cur_primary,
                    &mut cur_active,
                    &mut cur_modes,
                );
                let mut parts = line.split_whitespace();
                if let Some(name) = parts.next() {
                    cur_name = Some(name.to_string());
                    cur_primary = line.contains(" primary ");
                }
            } else if line.contains(" disconnected") {
                flush(
                    &mut monitors,
                    &mut cur_name,
                    cur_primary,
                    &mut cur_active,
                    &mut cur_modes,
                );
            } else if cur_name.is_some() && line.starts_with(' ') {
                let mut tokens = line.split_whitespace();
                let Some(res_tok) = tokens.next() else {
                    continue;
                };
                let Some((ws, hs)) = res_tok.split_once('x') else {
                    continue;
                };
                let (Ok(w), Ok(h)) = (ws.parse::<u32>(), hs.parse::<u32>()) else {
                    continue;
                };
                if w < 800 || h < 600 {
                    continue;
                }
                for rate_tok in tokens {
                    let is_cur = rate_tok.contains('*');
                    let clean = rate_tok.trim_end_matches(['*', '+']);
                    if let Ok(hz_f) = clean.parse::<f32>() {
                        let hz = hz_f.round() as u32;
                        if (30..=1000).contains(&hz) {
                            let mode = DisplayMode {
                                width: w,
                                height: h,
                                hz,
                                scaling: DisplayScaling::Default,
                            };
                            if !cur_modes.iter().any(|m| m.same_geometry_hz(&mode)) {
                                cur_modes.push(mode);
                            }
                            if is_cur {
                                cur_active = Some(mode);
                            }
                        }
                    }
                }
            }
        }
        flush(
            &mut monitors,
            &mut cur_name,
            cur_primary,
            &mut cur_active,
            &mut cur_modes,
        );
        monitors
    }

    pub fn apply_mode(device_name: &str, mode: DisplayMode) -> Result<(), String> {
        let status = Command::new("xrandr")
            .args([
                "--output",
                device_name,
                "--mode",
                &format!("{}x{}", mode.width, mode.height),
                "--rate",
                &mode.hz.to_string(),
            ])
            .status()
            .map_err(|e| format!("xrandr failed: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("xrandr exited with {status}"))
        }
    }
}

// ---------------------------------------------------------------------------
// macOS Stub
// ---------------------------------------------------------------------------
#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    pub fn enumerate_monitors(_saved_presets: &[DisplayPresetConfig]) -> Vec<MonitorDisplay> {
        Vec::new()
    }

    pub fn apply_mode(_device_name: &str, _mode: DisplayMode) -> Result<(), String> {
        Err("Display switching is supported on Windows and Linux (X11/xrandr)".to_string())
    }
}

pub fn enumerate_monitors(saved_presets: &[DisplayPresetConfig]) -> Vec<MonitorDisplay> {
    platform::enumerate_monitors(saved_presets)
}

pub fn apply_mode(device_name: &str, mode: DisplayMode) -> Result<(), String> {
    platform::apply_mode(device_name, mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspect_ratio_classification_handles_gaming_resolutions() {
        assert_eq!(compute_aspect_label(1920, 1080), "16:9");
        assert_eq!(compute_aspect_label(2560, 1440), "16:9");
        assert_eq!(compute_aspect_label(1366, 768), "16:9");
        assert_eq!(compute_aspect_label(1440, 1080), "4:3");
        assert_eq!(compute_aspect_label(1280, 960), "4:3");
        assert_eq!(compute_aspect_label(1024, 768), "4:3");
        assert_eq!(compute_aspect_label(1680, 1050), "16:10");
        assert_eq!(compute_aspect_label(1728, 1080), "16:10");
        assert_eq!(compute_aspect_label(1280, 1024), "5:4");
        assert_eq!(compute_aspect_label(3440, 1440), "21:9");
        assert_eq!(compute_aspect_label(5120, 1440), "32:9");
    }

    #[test]
    fn quick_presets_curate_native_and_4x3_stretched_at_165hz() {
        let native = DisplayMode {
            width: 1920,
            height: 1080,
            hz: 165,
            scaling: DisplayScaling::Default,
        };
        let modes = vec![
            native,
            DisplayMode { width: 1920, height: 1080, hz: 144, scaling: DisplayScaling::Default },
            DisplayMode { width: 1920, height: 1080, hz: 60, scaling: DisplayScaling::Default },
            DisplayMode { width: 1440, height: 1080, hz: 165, scaling: DisplayScaling::Default },
            DisplayMode { width: 1280, height: 960, hz: 165, scaling: DisplayScaling::Default },
            DisplayMode { width: 1680, height: 1050, hz: 165, scaling: DisplayScaling::Default },
            DisplayMode { width: 1024, height: 768, hz: 165, scaling: DisplayScaling::Default },
        ];
        let presets = build_quick_presets("\\\\.\\DISPLAY1", native, &modes, &[]);
        assert_eq!(presets[0].width, 1920);
        assert_eq!(presets[0].height, 1080);
        assert_eq!(presets[0].hz, 165);
        assert!(presets.iter().any(|p| p.width == 1440 && p.height == 1080 && p.hz == 165));
        assert!(presets.iter().any(|p| p.width == 1280 && p.height == 960 && p.hz == 165));
        assert!(presets.iter().any(|p| p.width == 1680 && p.height == 1050 && p.hz == 165));
    }
}
