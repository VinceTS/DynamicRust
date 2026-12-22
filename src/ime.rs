// Pure-Rust EVKey-style Vietnamese IME Engine (Telex, VNI, Simple Telex)
// Cross-platform engine + native Win32 WH_KEYBOARD_LL / SendInput global hook backend.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use crate::config::AppConfig;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImeMethod {
    Telex = 0,
    Vni = 1,
    SimpleTelex = 2,
}

impl ImeMethod {
    pub fn from_str_code(s: &str) -> Self {
        match s {
            "vni" => Self::Vni,
            "simple-telex" => Self::SimpleTelex,
            _ => Self::Telex,
        }
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Vni,
            2 => Self::SimpleTelex,
            _ => Self::Telex,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Telex => "Telex",
            Self::Vni => "VNI",
            Self::SimpleTelex => "Simple Telex",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImeHotkey {
    CtrlShift = 0,
    AltZ = 1,
    Off = 2,
}

impl ImeHotkey {
    pub fn from_str_code(s: &str) -> Self {
        match s {
            "alt-z" => Self::AltZ,
            "off" => Self::Off,
            _ => Self::CtrlShift,
        }
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AltZ,
            2 => Self::Off,
            _ => Self::CtrlShift,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ImeOptions {
    pub method: ImeMethod,
    pub modern_tone: bool,
    pub free_tone: bool,
    pub auto_restore_english: bool,
}

impl Default for ImeOptions {
    fn default() -> Self {
        Self {
            method: ImeMethod::Telex,
            modern_tone: true,
            free_tone: true,
            auto_restore_english: true,
        }
    }
}

impl ImeOptions {
    #[allow(dead_code)]
    pub fn from_config(cfg: &AppConfig) -> Self {
        Self {
            method: ImeMethod::from_str_code(&cfg.ime_method),
            modern_tone: cfg.ime_modern_tone,
            free_tone: cfg.ime_free_tone,
            auto_restore_english: cfg.ime_auto_restore,
        }
    }
}

/// Result of feeding one typed character to `VietnameseEngine`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Let the OS handle the keystroke normally (zero SendInput overhead).
    PassThrough,
    /// Swallow the current keystroke, send `backspaces` Backspace keys, then inject `text`.
    Replace { backspaces: usize, text: String },
}

// 12 Vietnamese base vowels × 6 tones: [None, Sắc, Huyền, Hỏi, Ngã, Nặng]
#[rustfmt::skip]
const VOWEL_LOWER: [[char; 6]; 12] = [
    ['a', 'á', 'à', 'ả', 'ã', 'ạ'], // 0: a
    ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'], // 1: ă
    ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'], // 2: â
    ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'], // 3: e
    ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'], // 4: ê
    ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'], // 5: i
    ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'], // 6: o
    ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'], // 7: ô
    ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'], // 8: ơ
    ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'], // 9: u
    ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'], // 10: ư
    ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'], // 11: y
];

#[rustfmt::skip]
const VOWEL_UPPER: [[char; 6]; 12] = [
    ['A', 'Á', 'À', 'Ả', 'Ã', 'Ạ'],
    ['Ă', 'Ắ', 'Ằ', 'Ẳ', 'Ẵ', 'Ặ'],
    ['Â', 'Ấ', 'Ầ', 'Ẩ', 'Ẫ', 'Ậ'],
    ['E', 'É', 'È', 'Ẻ', 'Ẽ', 'Ẹ'],
    ['Ê', 'Ế', 'Ề', 'Ể', 'Ễ', 'Ệ'],
    ['I', 'Í', 'Ì', 'Ỉ', 'Ĩ', 'Ị'],
    ['O', 'Ó', 'Ò', 'Ỏ', 'Õ', 'Ọ'],
    ['Ô', 'Ố', 'Ồ', 'Ổ', 'Ỗ', 'Ộ'],
    ['Ơ', 'Ớ', 'Ờ', 'Ở', 'Ỡ', 'Ơ'], // fixed below in helper? Wait: Ợ!
    ['U', 'Ú', 'Ù', 'Ủ', 'Ũ', 'Ụ'],
    ['Ư', 'Ứ', 'Ừ', 'Ử', 'Ữ', 'Ự'],
    ['Y', 'Ý', 'Ỳ', 'Ỷ', 'Ỹ', 'Ỵ'],
];

#[inline]
fn compose_vowel(v_idx: usize, tone: u8, upper: bool) -> char {
    let t = (tone as usize).min(5);
    if upper {
        if v_idx == 8 && t == 5 {
            'Ợ'
        } else {
            VOWEL_UPPER[v_idx][t]
        }
    } else {
        VOWEL_LOWER[v_idx][t]
    }
}

/// Decomposes a Vietnamese vowel char into `(vowel_idx 0..12, tone 0..6, is_upper)`.
fn decompose_vowel(ch: char) -> Option<(usize, u8, bool)> {
    if ch == 'Ợ' {
        return Some((8, 5, true));
    }
    for (vi, row) in VOWEL_LOWER.iter().enumerate() {
        for (ti, &c) in row.iter().enumerate() {
            if c == ch {
                return Some((vi, ti as u8, false));
            }
        }
    }
    for (vi, row) in VOWEL_UPPER.iter().enumerate() {
        for (ti, &c) in row.iter().enumerate() {
            if c == ch {
                return Some((vi, ti as u8, true));
            }
        }
    }
    None
}

#[inline]
fn is_vowel_char(ch: char) -> bool {
    decompose_vowel(ch).is_some()
}

/// Returns base ASCII vowel (`a, e, i, o, u, y`) for any Vietnamese vowel index.
#[inline]
fn base_ascii_vowel(v_idx: usize) -> char {
    match v_idx {
        0..=2 => 'a',
        3..=4 => 'e',
        5 => 'i',
        6..=8 => 'o',
        9..=10 => 'u',
        _ => 'y',
    }
}

#[inline]
fn vowel_has_diacritic(v_idx: usize) -> bool {
    matches!(v_idx, 1 | 2 | 4 | 7 | 8 | 10)
}

/// Splits a rendered word into `(onset_end, vowel_end)` indices over `chars`.
/// Correctly handles `gi` + vowel (e.g. `già`, `giữ`, `giờ`) and `qu` + vowel (e.g. `quà`, `quốc`, `quý`).
fn split_syllable_spans(chars: &[char]) -> (usize, usize) {
    let n = chars.len();
    if n == 0 {
        return (0, 0);
    }
    let mut onset_end = 0;
    while onset_end < n && !is_vowel_char(chars[onset_end]) {
        onset_end += 1;
    }

    // Handle `qu` + vowel: `u` is part of the onset when another vowel follows
    if onset_end == 1 && chars[0].eq_ignore_ascii_case(&'q') && onset_end < n {
        if let Some((vi, _, _)) = decompose_vowel(chars[1]) {
            if vi == 9 && n >= 3 && is_vowel_char(chars[2]) {
                onset_end = 2;
            }
        }
    }

    // Handle `gi` + vowel: `i` is part of the onset when another vowel follows (unless `i` already has tone and no other vowel)
    if onset_end == 1 && chars[0].eq_ignore_ascii_case(&'g') && onset_end < n {
        if let Some((vi, _, _)) = decompose_vowel(chars[1]) {
            if vi == 5 && n >= 3 && is_vowel_char(chars[2]) {
                onset_end = 2;
            }
        }
    }

    let mut vowel_end = onset_end;
    while vowel_end < n && is_vowel_char(chars[vowel_end]) {
        vowel_end += 1;
    }
    (onset_end, vowel_end)
}

fn is_valid_vietnamese_onset(onset: &str) -> bool {
    matches!(
        onset,
        "" | "b"
            | "c"
            | "ch"
            | "d"
            | "đ"
            | "g"
            | "gh"
            | "gi"
            | "h"
            | "k"
            | "kh"
            | "l"
            | "m"
            | "n"
            | "ng"
            | "ngh"
            | "nh"
            | "p"
            | "ph"
            | "q"
            | "qu"
            | "r"
            | "s"
            | "t"
            | "th"
            | "tr"
            | "v"
            | "x"
    )
}

fn is_valid_vietnamese_coda(coda: &str) -> bool {
    matches!(coda, "" | "c" | "ch" | "m" | "n" | "ng" | "nh" | "p" | "t")
}

fn is_stop_coda(coda: &str) -> bool {
    matches!(coda, "c" | "ch" | "p" | "t")
}

/// Checks if a vowel cluster (toneless, lowercase) is a valid Vietnamese vowel sequence (or in-progress prefix).
fn is_valid_vowel_cluster(vowels: &str, has_coda: bool, finalized: bool) -> bool {
    match vowels.chars().count() {
        0 => true,
        1 => true,
        2 => {
            if finalized {
                if has_coda {
                    matches!(
                        vowels,
                        "iê" | "yê" | "uô" | "ươ" | "oa" | "oă" | "oe" | "oo" | "uâ" | "uê" | "uy"
                    )
                } else {
                    matches!(
                        vowels,
                        "ai" | "ao"
                            | "au"
                            | "ay"
                            | "âu"
                            | "ây"
                            | "eo"
                            | "êu"
                            | "ia"
                            | "iu"
                            | "oa"
                            | "oe"
                            | "oi"
                            | "ôi"
                            | "ơi"
                            | "ua"
                            | "uê"
                            | "ui"
                            | "uơ"
                            | "uy"
                            | "ưa"
                            | "ưi"
                            | "ưu"
                    )
                }
            } else if has_coda {
                matches!(
                    vowels,
                    "iê" | "ie"
                        | "yê"
                        | "ye"
                        | "uô"
                        | "uo"
                        | "ươ"
                        | "uơ"
                        | "ưo"
                        | "oa"
                        | "oă"
                        | "oe"
                        | "oo"
                        | "uâ"
                        | "ua"
                        | "uê"
                        | "ue"
                        | "uy"
                        | "ia"
                )
            } else {
                matches!(
                    vowels,
                    "ai" | "ao"
                        | "au"
                        | "ay"
                        | "âu"
                        | "ây"
                        | "eo"
                        | "êu"
                        | "eu"
                        | "ia"
                        | "iê"
                        | "ie"
                        | "iu"
                        | "oa"
                        | "oă"
                        | "oe"
                        | "oi"
                        | "ôi"
                        | "ơi"
                        | "oo"
                        | "ua"
                        | "uâ"
                        | "uê"
                        | "ue"
                        | "ui"
                        | "uô"
                        | "uo"
                        | "uơ"
                        | "ưo"
                        | "ươ"
                        | "uy"
                        | "ưa"
                        | "ưi"
                        | "ưu"
                        | "yê"
                        | "ye"
                )
            }
        }
        3 => {
            if finalized {
                if has_coda {
                    matches!(vowels, "uyê" | "oai" | "uai")
                } else {
                    matches!(
                        vowels,
                        "iêu"
                            | "yêu"
                            | "oai"
                            | "oao"
                            | "oay"
                            | "oeo"
                            | "uai"
                            | "uay"
                            | "uôi"
                            | "ươi"
                            | "ươu"
                            | "uya"
                            | "uyu"
                    )
                }
            } else if has_coda {
                matches!(vowels, "uyê" | "uye" | "oai" | "uai")
            } else {
                matches!(
                    vowels,
                    "iêu"
                        | "ieu"
                        | "yêu"
                        | "yeu"
                        | "oai"
                        | "oao"
                        | "oay"
                        | "oeo"
                        | "uai"
                        | "uay"
                        | "uôi"
                        | "uoi"
                        | "ươi"
                        | "uơi"
                        | "ưoi"
                        | "ươu"
                        | "uơu"
                        | "ưou"
                        | "uya"
                        | "uyê"
                        | "uye"
                        | "uyu"
                )
            }
        }
        _ => false,
    }
}

/// Validates whether `chars` is a phonotactically plausible Vietnamese syllable (during typing or at word end).
fn is_plausible_vietnamese(chars: &[char], finalized: bool) -> bool {
    if chars.is_empty() {
        return true;
    }
    let (onset_end, vowel_end) = split_syllable_spans(chars);

    // Every char after vowel_end must be a consonant (no vowel-after-coda like "téti", "úer"!)
    for &c in &chars[vowel_end..] {
        if is_vowel_char(c) {
            return false;
        }
    }

    let onset: String = chars[..onset_end]
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    if !is_valid_vietnamese_onset(&onset) {
        return false;
    }

    // `q` must be followed by `u` (if vowels already started)
    if onset == "q" && vowel_end > onset_end {
        if let Some((vi, _, _)) = decompose_vowel(chars[onset_end]) {
            if vi != 9 {
                return false;
            }
        }
    }

    let coda: String = chars[vowel_end..]
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    if !is_valid_vietnamese_coda(&coda) {
        return false;
    }

    let mut toneless_vowels = String::new();
    let mut tone_found: u8 = 0;
    for &c in &chars[onset_end..vowel_end] {
        if let Some((vi, t, _)) = decompose_vowel(c) {
            toneless_vowels.push(compose_vowel(vi, 0, false));
            if t != 0 {
                tone_found = t;
            }
        }
    }

    if !is_valid_vowel_cluster(&toneless_vowels, !coda.is_empty(), finalized) {
        return false;
    }

    // Stop codas (c, ch, p, t) in Vietnamese can ONLY carry sắc (1) or nặng (5),
    // never huyền (2), hỏi (3), or ngã (4)!
    if is_stop_coda(&coda) && matches!(tone_found, 2..=4) {
        return false;
    }

    // At word end, check extra strict rules (e.g. `ng`/`nh`/`ch` spelling constraints or uncombined `uơ` with coda)
    if finalized && !coda.is_empty() {
        // `nh`/`ch` codas only follow a, ê, i, y, oa, uy, uê (not o, u, ư, ô, ơ, ă, â)
        if matches!(coda.as_str(), "nh" | "ch") {
            let last_v = toneless_vowels.chars().last().unwrap_or(' ');
            if !matches!(last_v, 'a' | 'ê' | 'e' | 'i' | 'y') {
                return false;
            }
        }
        // `c` coda cannot follow `i` alone or `ê` alone (those use `ch`, except `iêc`, `ooc`)
        if coda == "c" && matches!(toneless_vowels.as_str(), "e" | "ê" | "i" | "y") {
            return false;
        }
    }

    true
}

/// Computes which vowel index within `chars` should carry the tone mark, following
/// EVKey Modern (`hoà, thuý, oà, oé`) or Classic (`hòa, thúy, òa, óe`) placement rules.
fn choose_tone_index(chars: &[char], modern_tone: bool) -> Option<usize> {
    let (onset_end, vowel_end) = split_syllable_spans(chars);
    let v_count = vowel_end.saturating_sub(onset_end);
    if v_count == 0 {
        return None;
    }
    if v_count == 1 {
        return Some(onset_end);
    }

    let has_coda = vowel_end < chars.len();
    let v_indices: Vec<usize> = (onset_end..vowel_end)
        .filter_map(|i| decompose_vowel(chars[i]).map(|(vi, _, _)| vi))
        .collect();
    if v_indices.len() != v_count {
        return Some(onset_end);
    }

    // 1. If there is a diacritic vowel (`ă, â, ê, ô, ơ, ư`), it gets priority.
    //    If TWO diacritic vowels exist (`ươ` in `được`, `người`), the SECOND (`ơ`) gets the tone!
    let mut last_diacritic: Option<usize> = None;
    for (offset, &vi) in v_indices.iter().enumerate() {
        if vowel_has_diacritic(vi) {
            last_diacritic = Some(onset_end + offset);
        }
    }
    if let Some(pos) = last_diacritic {
        // Exception: `ươ` followed by nothing or coda -> `ơ` is last_diacritic (correct!)
        // Exception: `uyê` -> `ê` is last_diacritic (correct!)
        // Exception: `iêu`, `uôi`, `ươi`, `ươu` -> `ê`/`ô`/`ơ` is last_diacritic (correct!)
        // Exception: `ưa` (`mưa`, `cửa`, `lửa`) -> `ư` is last_diacritic (correct!)
        // Exception: `ưi`, `ưu` -> `ư` is last_diacritic (correct!)
        // Exception: `oă` (`hoặc`, `xoắn`) -> `ă` is last_diacritic (correct!)
        return Some(pos);
    }

    // 2. Two plain vowels:
    if v_count == 2 {
        if has_coda {
            return Some(onset_end + 1);
        }
        let pair = (base_ascii_vowel(v_indices[0]), base_ascii_vowel(v_indices[1]));
        if modern_tone && matches!(pair, ('o', 'a') | ('o', 'e') | ('u', 'y')) {
            return Some(onset_end + 1);
        }
        return Some(onset_end);
    }

    // 3. Three plain vowels (`oai, oay, uai, uay, uya, uyu`, etc.): middle vowel!
    Some(onset_end + 1)
}

/// Moves any existing tone in `chars` to the optimal phonological vowel position.
fn reposition_tone(chars: &mut [char], modern_tone: bool) {
    let mut existing_tone = 0u8;
    for c in chars.iter_mut() {
        if let Some((vi, t, upper)) = decompose_vowel(*c) {
            if t != 0 {
                existing_tone = t;
                *c = compose_vowel(vi, 0, upper);
            }
        }
    }
    if existing_tone != 0 {
        if let Some(idx) = choose_tone_index(chars, modern_tone) {
            if let Some((vi, _, upper)) = decompose_vowel(chars[idx]) {
                chars[idx] = compose_vowel(vi, existing_tone, upper);
            }
        }
    }
}

/// Auto-upgrades `uơ` → `ươ` when followed by a coda or third vowel (and onset isn't `qu`),
/// matching EVKey's effortless `duowc` → `được`, `nguowif` → `người`, `huowngs` → `hướng`.
fn upgrade_uo_horn_if_needed(chars: &mut [char]) {
    let (onset_end, vowel_end) = split_syllable_spans(chars);
    let is_qu = onset_end == 2
        && chars[0].eq_ignore_ascii_case(&'q')
        && chars[1].eq_ignore_ascii_case(&'u');
    if is_qu {
        return;
    }
    let v_count = vowel_end.saturating_sub(onset_end);
    let has_coda = vowel_end < chars.len();
    if v_count >= 2 && (has_coda || v_count >= 3) {
        if let (Some((v0, t0, u0)), Some((v1, _, _))) = (
            decompose_vowel(chars[onset_end]),
            decompose_vowel(chars[onset_end + 1]),
        ) {
            if v0 == 9 && v1 == 8 {
                chars[onset_end] = compose_vowel(10, t0, u0);
            }
        }
    }
}

/// Computes the minimal `KeyAction::Replace` to morph `old` into `new` (only backspaces the changed suffix!).
fn diff_to_action(old: &[char], new: &[char]) -> KeyAction {
    let mut common = 0usize;
    while common < old.len() && common < new.len() && old[common] == new[common] {
        common += 1;
    }
    let backspaces = old.len() - common;
    let text: String = new[common..].iter().collect();
    KeyAction::Replace { backspaces, text }
}

/// Stateful per-word EVKey-style Vietnamese IME engine.
#[derive(Debug, Clone)]
pub struct VietnameseEngine {
    pub options: ImeOptions,
    raw: Vec<char>,
    rendered: Vec<char>,
    /// True once the current word has been undone or restored to raw English so further keys pass through cleanly.
    raw_locked: bool,
}

impl Default for VietnameseEngine {
    fn default() -> Self {
        Self::new(ImeOptions::default())
    }
}

impl VietnameseEngine {
    pub fn new(options: ImeOptions) -> Self {
        Self {
            options,
            raw: Vec::with_capacity(32),
            rendered: Vec::with_capacity(32),
            raw_locked: false,
        }
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn set_options(&mut self, options: ImeOptions) {
        self.options = options;
    }

    pub fn reset(&mut self) {
        self.raw.clear();
        self.rendered.clear();
        self.raw_locked = false;
    }

    #[allow(dead_code)]
    pub fn current_word(&self) -> String {
        self.rendered.iter().collect()
    }

    /// Call when the user presses Backspace so our internal buffer stays synchronized.
    pub fn on_backspace(&mut self) {
        if !self.rendered.is_empty() {
            self.rendered.pop();
        }
        if !self.raw.is_empty() {
            self.raw.pop();
        }
        if self.rendered.is_empty() {
            self.raw.clear();
            self.raw_locked = false;
        }
    }

    /// Call on word boundaries (Space, Enter, Tab, punctuation).
    /// If `auto_restore_english` is ON and the completed word is invalid Vietnamese, returns a
    /// `Replace` action that restores the raw English spelling + appends the delimiter `delim` (if `Some`).
    pub fn on_word_boundary(&mut self, delim: Option<char>) -> KeyAction {
        let mut action = KeyAction::PassThrough;
        if self.options.auto_restore_english
            && !self.raw_locked
            && !self.rendered.is_empty()
            && self.rendered != self.raw
            && !is_plausible_vietnamese(&self.rendered, true)
        {
            let mut target = self.raw.clone();
            if let Some(d) = delim {
                target.push(d);
            }
            action = diff_to_action(&self.rendered, &target);
        }
        self.reset();
        action
    }

    /// Feeds one typed character into the IME engine.
    pub fn process_char(&mut self, ch: char) -> KeyAction {
        let is_vni = self.options.method == ImeMethod::Vni;
        let is_word_key = ch.is_ascii_alphabetic()
            || (is_vni && ch.is_ascii_digit())
            || (self.options.method == ImeMethod::Telex && matches!(ch, '[' | ']'));

        if !is_word_key {
            return self.on_word_boundary(Some(ch));
        }

        // Prevent runaway buffers on huge pasted/typed tokens
        if self.raw.len() >= 28 {
            self.reset();
            return KeyAction::PassThrough;
        }

        let old_rendered = self.rendered.clone();
        self.raw.push(ch);

        if self.raw_locked {
            self.rendered.push(ch);
            return KeyAction::PassThrough;
        }

        // If onset is already non-Vietnamese (e.g. `br`, `cl`, `fr`, `pr`, `sc`, `st`, `sw`, `f`, `j`, `z`),
        // skip Vietnamese transformations immediately for zero-flicker English typing!
        if self.options.auto_restore_english && !self.rendered.is_empty() {
            let (onset_end, vowel_end) = split_syllable_spans(&self.rendered);
            if vowel_end == onset_end {
                let onset_low: String = self.rendered[..onset_end]
                    .iter()
                    .map(|c| c.to_lowercase().next().unwrap_or(*c))
                    .collect();
                if !is_valid_vietnamese_onset(&onset_low) {
                    self.raw_locked = true;
                    self.rendered.push(ch);
                    return KeyAction::PassThrough;
                }
            }
        }

        let low = ch.to_ascii_lowercase();
        let upper = ch.is_ascii_uppercase();

        // Try Vietnamese transformation first
        let transform_result = match self.options.method {
            ImeMethod::Telex => self.try_telex(low, upper, true),
            ImeMethod::SimpleTelex => self.try_telex(low, upper, false),
            ImeMethod::Vni => self.try_vni(low),
        };

        match transform_result {
            TransformOutcome::Applied(mut next) => {
                upgrade_uo_horn_if_needed(&mut next);
                reposition_tone(&mut next, self.options.modern_tone);
                // Guard: if transforming produced an impossible syllable right away (e.g. invalid onset),
                // reject the transform and keep literal character!
                if self.options.auto_restore_english && !is_plausible_vietnamese(&next, false) {
                    self.rendered.push(ch);
                    if self.rendered != self.raw && !is_plausible_vietnamese(&self.rendered, false) {
                        self.raw_locked = true;
                        self.rendered = self.raw.clone();
                        return diff_to_action(&old_rendered, &self.rendered);
                    }
                    return KeyAction::PassThrough;
                }
                self.rendered = next;
                diff_to_action(&old_rendered, &self.rendered)
            }
            TransformOutcome::Undone(next) => {
                // Double-key undo (e.g. `aaa`->`aa`, `ddd`->`dd`, `ass`->`as`)
                self.rendered = next;
                self.raw_locked = true;
                diff_to_action(&old_rendered, &self.rendered)
            }
            TransformOutcome::None => {
                // Literal character append
                let mut next = self.rendered.clone();
                next.push(ch);
                let prev_len = next.len() - 1;
                if prev_len > 0 {
                    upgrade_uo_horn_if_needed(&mut next);
                    reposition_tone(&mut next, self.options.modern_tone);
                }

                // Auto-restore English if appending this character breaks a previously transformed Vietnamese word
                if self.options.auto_restore_english
                    && self.rendered != self.raw[..self.raw.len() - 1]
                    && !is_plausible_vietnamese(&next, false)
                {
                    self.raw_locked = true;
                    self.rendered = self.raw.clone();
                    return diff_to_action(&old_rendered, &self.rendered);
                }

                // Check if `next` only differs by appending `ch` (PassThrough!) or if tone/ươ moved!
                let unchanged_prefix =
                    next.len() == old_rendered.len() + 1 && next[..old_rendered.len()] == old_rendered[..];
                self.rendered = next;
                if unchanged_prefix && self.rendered.last() == Some(&ch) {
                    KeyAction::PassThrough
                } else {
                    diff_to_action(&old_rendered, &self.rendered)
                }
            }
        }
    }

    fn try_telex(&self, low: char, upper: bool, allow_brackets_and_lone_w: bool) -> TransformOutcome {
        // 1. Standalone `[` -> `ư`, `]` -> `ơ` (full Telex)
        if allow_brackets_and_lone_w {
            if low == '[' {
                let mut next = self.rendered.clone();
                next.push(if upper { 'Ư' } else { 'ư' });
                return TransformOutcome::Applied(next);
            }
            if low == ']' {
                let mut next = self.rendered.clone();
                next.push(if upper { 'Ơ' } else { 'ơ' });
                return TransformOutcome::Applied(next);
            }
        }

        // 2. Tone keys: s (1), f (2), r (3), x (4), j (5), z (0 = remove tone)
        if let Some(tone) = match low {
            's' => Some(1u8),
            'f' => Some(2u8),
            'r' => Some(3u8),
            'x' => Some(4u8),
            'j' => Some(5u8),
            'z' => Some(0u8),
            _ => None,
        } {
            return self.apply_tone(tone, if upper { low.to_ascii_uppercase() } else { low });
        }

        // 3. `dd` -> `đ`
        if low == 'd' {
            return self.apply_dd(if upper { 'D' } else { 'd' });
        }

        // 4. Circumflex double-vowel: aa->â, ee->ê, oo->ô
        if matches!(low, 'a' | 'e' | 'o') {
            return self.apply_circumflex(low, if upper { low.to_ascii_uppercase() } else { low });
        }

        // 5. Horn / breve (`w`): aw->ă, ow->ơ, uw->ư, uow->ươ/uơ, uaw->ưa, oaw->oă, lone w->ư
        if low == 'w' {
            return self.apply_w(if upper { 'W' } else { 'w' }, allow_brackets_and_lone_w);
        }

        TransformOutcome::None
    }

    fn try_vni(&self, low: char) -> TransformOutcome {
        match low {
            '1' => self.apply_tone(1, '1'),
            '2' => self.apply_tone(2, '2'),
            '3' => self.apply_tone(3, '3'),
            '4' => self.apply_tone(4, '4'),
            '5' => self.apply_tone(5, '5'),
            '0' => self.apply_tone(0, '0'),
            '6' => self.apply_vni_circumflex('6'),
            '7' => self.apply_vni_horn('7'),
            '8' => self.apply_vni_breve('8'),
            '9' => self.apply_dd('9'),
            _ => TransformOutcome::None,
        }
    }

    fn apply_dd(&self, literal: char) -> TransformOutcome {
        if self.rendered.is_empty() {
            return TransformOutcome::None;
        }
        // Only transform leading `d` (or adjacent `d` when `!free_tone`)
        let target_idx = if self.options.free_tone {
            if matches!(self.rendered[0], 'd' | 'D' | 'đ' | 'Đ') {
                Some(0)
            } else {
                None
            }
        } else {
            let last = self.rendered.len() - 1;
            if matches!(self.rendered[last], 'd' | 'D' | 'đ' | 'Đ') {
                Some(last)
            } else {
                None
            }
        };

        let Some(idx) = target_idx else {
            return TransformOutcome::None;
        };
        let mut next = self.rendered.clone();
        match next[idx] {
            'd' => {
                next[idx] = 'đ';
                TransformOutcome::Applied(next)
            }
            'D' => {
                next[idx] = 'Đ';
                TransformOutcome::Applied(next)
            }
            'đ' => {
                next[idx] = 'd';
                next.push(literal);
                TransformOutcome::Undone(next)
            }
            'Đ' => {
                next[idx] = 'D';
                next.push(literal);
                TransformOutcome::Undone(next)
            }
            _ => TransformOutcome::None,
        }
    }

    fn apply_circumflex(&self, target_base: char, literal: char) -> TransformOutcome {
        if self.rendered.is_empty() {
            return TransformOutcome::None;
        }
        let (onset_end, vowel_end) = split_syllable_spans(&self.rendered);
        if vowel_end == onset_end {
            return TransformOutcome::None;
        }
        let search_range = if self.options.free_tone {
            onset_end..vowel_end
        } else {
            let last = self.rendered.len() - 1;
            if last >= onset_end && last < vowel_end {
                last..last + 1
            } else {
                return TransformOutcome::None;
            }
        };

        let (plain_v, circ_v) = match target_base {
            'a' => (0usize, 2usize),
            'e' => (3usize, 4usize),
            'o' => (6usize, 7usize),
            _ => return TransformOutcome::None,
        };

        for i in search_range.rev() {
            if let Some((vi, tone, upper)) = decompose_vowel(self.rendered[i]) {
                if base_ascii_vowel(vi) == target_base {
                    let mut next = self.rendered.clone();
                    if vi == circ_v {
                        // Undo: `â` + `a` -> `aa`
                        next[i] = compose_vowel(plain_v, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    } else {
                        next[i] = compose_vowel(circ_v, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                }
            }
        }
        TransformOutcome::None
    }

    fn apply_vni_circumflex(&self, literal: char) -> TransformOutcome {
        let (onset_end, vowel_end) = split_syllable_spans(&self.rendered);
        if vowel_end == onset_end {
            return TransformOutcome::None;
        }
        for i in (onset_end..vowel_end).rev() {
            if let Some((vi, tone, upper)) = decompose_vowel(self.rendered[i]) {
                let mut next = self.rendered.clone();
                match vi {
                    0 | 1 => {
                        next[i] = compose_vowel(2, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    2 => {
                        next[i] = compose_vowel(0, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    3 => {
                        next[i] = compose_vowel(4, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    4 => {
                        next[i] = compose_vowel(3, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    6 | 8 => {
                        next[i] = compose_vowel(7, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    7 => {
                        next[i] = compose_vowel(6, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    _ => {}
                }
            }
        }
        TransformOutcome::None
    }

    fn apply_vni_breve(&self, literal: char) -> TransformOutcome {
        let (onset_end, vowel_end) = split_syllable_spans(&self.rendered);
        for i in (onset_end..vowel_end).rev() {
            if let Some((vi, tone, upper)) = decompose_vowel(self.rendered[i]) {
                let mut next = self.rendered.clone();
                match vi {
                    0 | 2 => {
                        next[i] = compose_vowel(1, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    1 => {
                        next[i] = compose_vowel(0, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    _ => {}
                }
            }
        }
        TransformOutcome::None
    }

    fn apply_vni_horn(&self, literal: char) -> TransformOutcome {
        self.apply_horn_or_breve(literal, false, false)
    }

    fn apply_w(&self, literal: char, allow_lone_w: bool) -> TransformOutcome {
        self.apply_horn_or_breve(literal, true, allow_lone_w)
    }

    fn apply_horn_or_breve(
        &self,
        literal: char,
        allow_breve_a: bool,
        allow_lone_w: bool,
    ) -> TransformOutcome {
        let (onset_end, vowel_end) = split_syllable_spans(&self.rendered);
        let v_count = vowel_end.saturating_sub(onset_end);
        let has_coda = vowel_end < self.rendered.len();

        // Check if lone `w` -> `ư` (when there is no vowel yet and onset is valid Vietnamese)
        if v_count == 0 {
            if allow_lone_w {
                let onset_low: String = self.rendered.iter().map(|c| c.to_ascii_lowercase()).collect();
                if is_valid_vietnamese_onset(&onset_low) {
                    let mut next = self.rendered.clone();
                    next.push(if literal.is_ascii_uppercase() { 'Ư' } else { 'ư' });
                    return TransformOutcome::Applied(next);
                }
            }
            return TransformOutcome::None;
        }

        // Special compound handling for 2+ vowels:
        // 1) `uo` + w -> `ươ` (if coda or 3rd vowel) or `uơ` (bare, auto-upgrades later);
        //    if already `ươ` or `uơ` -> undo back to `uo` + literal!
        if v_count >= 2 {
            let d0 = decompose_vowel(self.rendered[onset_end]);
            let d1 = decompose_vowel(self.rendered[onset_end + 1]);
            if let (Some((v0, t0, u0)), Some((v1, t1, u1))) = (d0, d1) {
                let b0 = base_ascii_vowel(v0);
                let b1 = base_ascii_vowel(v1);
                // `uo` family
                if b0 == 'u' && b1 == 'o' {
                    let mut next = self.rendered.clone();
                    if v1 == 8 {
                        // Undo `ươ` / `uơ` -> `uo` + w/7
                        next[onset_end] = compose_vowel(9, t0, u0);
                        next[onset_end + 1] = compose_vowel(6, t1, u1);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    let is_qu = onset_end == 2
                        && self.rendered[0].eq_ignore_ascii_case(&'q')
                        && self.rendered[1].eq_ignore_ascii_case(&'u');
                    if !is_qu && (has_coda || v_count >= 3 || v0 == 10) {
                        next[onset_end] = compose_vowel(10, t0, u0);
                    }
                    next[onset_end + 1] = compose_vowel(8, t1, u1);
                    return TransformOutcome::Applied(next);
                }
                // `ua` + w -> `ưa` (`mưa`, `cửa`, `chưa`); undo `ưa` + w -> `ua` + w
                if b0 == 'u' && b1 == 'a' {
                    let mut next = self.rendered.clone();
                    if v0 == 10 {
                        next[onset_end] = compose_vowel(9, t0, u0);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    next[onset_end] = compose_vowel(10, t0, u0);
                    return TransformOutcome::Applied(next);
                }
                // `oa` + w -> `oă` (`hoặc`, `xoắn`); undo `oă` + w -> `oa` + w
                if allow_breve_a && b0 == 'o' && b1 == 'a' {
                    let mut next = self.rendered.clone();
                    if v1 == 1 {
                        next[onset_end + 1] = compose_vowel(0, t1, u1);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    next[onset_end + 1] = compose_vowel(1, t1, u1);
                    return TransformOutcome::Applied(next);
                }
            }
        }

        // General single-vowel horn/breve search (back to front)
        for i in (onset_end..vowel_end).rev() {
            if let Some((vi, tone, upper)) = decompose_vowel(self.rendered[i]) {
                let mut next = self.rendered.clone();
                match vi {
                    0 | 2 if allow_breve_a => {
                        next[i] = compose_vowel(1, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    1 if allow_breve_a => {
                        next[i] = compose_vowel(0, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    6 | 7 => {
                        next[i] = compose_vowel(8, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    8 => {
                        next[i] = compose_vowel(6, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    9 => {
                        next[i] = compose_vowel(10, tone, upper);
                        return TransformOutcome::Applied(next);
                    }
                    10 => {
                        // Special case: lone `w` produced `ư`, second `w` undoes to literal `w`!
                        if self.rendered.len() == 1
                            && self.raw.len() == 2
                            && self.raw[0].eq_ignore_ascii_case(&'w')
                        {
                            return TransformOutcome::Undone(vec![self.raw[0]]);
                        }
                        next[i] = compose_vowel(9, tone, upper);
                        next.push(literal);
                        return TransformOutcome::Undone(next);
                    }
                    _ => {}
                }
            }
        }

        TransformOutcome::None
    }

    fn apply_tone(&self, new_tone: u8, literal: char) -> TransformOutcome {
        let (onset_end, vowel_end) = split_syllable_spans(&self.rendered);
        if vowel_end == onset_end {
            return TransformOutcome::None;
        }

        // If `!free_tone`, only allow tone key when cursor is right after vowels or valid coda
        if !self.options.free_tone && vowel_end < self.rendered.len() {
            return TransformOutcome::None;
        }

        // Find any existing tone in the vowel span
        let mut current_tone = 0u8;
        let mut next = self.rendered.clone();
        for c in &mut next[onset_end..vowel_end] {
            if let Some((vi, t, upper)) = decompose_vowel(*c) {
                if t != 0 {
                    current_tone = t;
                    *c = compose_vowel(vi, 0, upper);
                }
            }
        }

        // `z` / `0` removes tone (if there was one; otherwise pass through literally)
        if new_tone == 0 {
            if current_tone != 0 {
                return TransformOutcome::Applied(next);
            }
            return TransformOutcome::None;
        }

        // Double-pressing the exact same tone key undoes the tone and inserts the literal key (`ass` -> `as`)
        if current_tone == new_tone {
            next.push(literal);
            return TransformOutcome::Undone(next);
        }

        if let Some(idx) = choose_tone_index(&next, self.options.modern_tone) {
            if let Some((vi, _, upper)) = decompose_vowel(next[idx]) {
                next[idx] = compose_vowel(vi, new_tone, upper);
                return TransformOutcome::Applied(next);
            }
        }
        TransformOutcome::None
    }
}

enum TransformOutcome {
    None,
    Applied(Vec<char>),
    Undone(Vec<char>),
}

/// Shared atomic runtime configuration for the OS keyboard hook thread (zero Mutex contention on keypress!).
pub struct ImeSharedState {
    pub enabled: AtomicBool,
    pub vietnamese: AtomicBool,
    pub method: AtomicU8,
    pub modern_tone: AtomicBool,
    pub free_tone: AtomicBool,
    pub auto_restore: AtomicBool,
    pub fix_browser: AtomicBool,
    pub auto_disable_fullscreen: AtomicBool,
    pub in_fullscreen: AtomicBool,
    pub hotkey: AtomicU8,
}

impl ImeSharedState {
    pub fn from_config(cfg: &AppConfig) -> Self {
        Self {
            enabled: AtomicBool::new(cfg.ime_enabled),
            vietnamese: AtomicBool::new(cfg.ime_vietnamese),
            method: AtomicU8::new(ImeMethod::from_str_code(&cfg.ime_method) as u8),
            modern_tone: AtomicBool::new(cfg.ime_modern_tone),
            free_tone: AtomicBool::new(cfg.ime_free_tone),
            auto_restore: AtomicBool::new(cfg.ime_auto_restore),
            fix_browser: AtomicBool::new(cfg.ime_fix_browser),
            auto_disable_fullscreen: AtomicBool::new(cfg.ime_auto_disable_fullscreen),
            in_fullscreen: AtomicBool::new(false),
            hotkey: AtomicU8::new(ImeHotkey::from_str_code(&cfg.ime_hotkey) as u8),
        }
    }

    pub fn sync_from_config(&self, cfg: &AppConfig) {
        self.enabled.store(cfg.ime_enabled, Ordering::Relaxed);
        self.vietnamese.store(cfg.ime_vietnamese, Ordering::Relaxed);
        self.method
            .store(ImeMethod::from_str_code(&cfg.ime_method) as u8, Ordering::Relaxed);
        self.modern_tone.store(cfg.ime_modern_tone, Ordering::Relaxed);
        self.free_tone.store(cfg.ime_free_tone, Ordering::Relaxed);
        self.auto_restore.store(cfg.ime_auto_restore, Ordering::Relaxed);
        self.fix_browser.store(cfg.ime_fix_browser, Ordering::Relaxed);
        self.auto_disable_fullscreen
            .store(cfg.ime_auto_disable_fullscreen, Ordering::Relaxed);
        self.hotkey
            .store(ImeHotkey::from_str_code(&cfg.ime_hotkey) as u8, Ordering::Relaxed);
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn snapshot_options(&self) -> ImeOptions {
        ImeOptions {
            method: ImeMethod::from_u8(self.method.load(Ordering::Relaxed)),
            modern_tone: self.modern_tone.load(Ordering::Relaxed),
            free_tone: self.free_tone.load(Ordering::Relaxed),
            auto_restore_english: self.auto_restore.load(Ordering::Relaxed),
        }
    }
}

// ---------------------------------------------------------------------------
// Windows Global Keyboard Hook Backend (WH_KEYBOARD_LL + SendInput)
// ---------------------------------------------------------------------------
#[cfg(target_os = "windows")]
mod win_backend {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::AtomicIsize;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_ESCAPE,
        VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
        VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetClassNameW, GetForegroundWindow, GetMessageW,
        PostMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
        WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    };

    const RUSTAMIC_IME_MAGIC: usize = 0x5255_5354_494D; // "RUSTIM"

    struct HookTls {
        shared: Arc<ImeSharedState>,
        engine: VietnameseEngine,
        last_fg_hwnd: isize,
        notify_hwnd: isize,
        notify_msg: u32,
        ctrl_shift_armed: bool,
        other_key_during_combo: bool,
    }

    thread_local! {
        static HOOK_TLS: RefCell<Option<HookTls>> = const { RefCell::new(None) };
    }

    static HOOK_THREAD_ID: AtomicU8 = AtomicU8::new(0);
    static HOOK_TID_FULL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    pub struct ImeController {
        pub shared: Arc<ImeSharedState>,
        _notify_hwnd: AtomicIsize,
    }

    impl ImeController {
        pub fn start(cfg: &AppConfig, notify_hwnd: HWND, notify_msg: u32) -> Self {
            let shared = Arc::new(ImeSharedState::from_config(cfg));
            let shared_bg = Arc::clone(&shared);
            let hwnd_raw = notify_hwnd.0 as isize;
            let _ = std::thread::Builder::new()
                .name("rustamic-ime".into())
                .stack_size(256 * 1024)
                .spawn(move || {
                    let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                    HOOK_TID_FULL.store(tid, Ordering::Relaxed);
                    HOOK_THREAD_ID.store(1, Ordering::Relaxed);

                    HOOK_TLS.with(|cell| {
                        *cell.borrow_mut() = Some(HookTls {
                            engine: VietnameseEngine::new(shared_bg.snapshot_options()),
                            shared: shared_bg,
                            last_fg_hwnd: 0,
                            notify_hwnd: hwnd_raw,
                            notify_msg,
                            ctrl_shift_armed: false,
                            other_key_during_combo: false,
                        });
                    });

                    let kb_hook = unsafe {
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0)
                            .unwrap_or(HHOOK::default())
                    };
                    let ms_hook = unsafe {
                        SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), None, 0)
                            .unwrap_or(HHOOK::default())
                    };

                    let mut msg = MSG::default();
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                        if !kb_hook.is_invalid() {
                            let _ = UnhookWindowsHookEx(kb_hook);
                        }
                        if !ms_hook.is_invalid() {
                            let _ = UnhookWindowsHookEx(ms_hook);
                        }
                    }

                    HOOK_TLS.with(|cell| {
                        *cell.borrow_mut() = None;
                    });
                });

            Self {
                shared,
                _notify_hwnd: AtomicIsize::new(hwnd_raw),
            }
        }

        pub fn sync_config(&self, cfg: &AppConfig) {
            self.shared.sync_from_config(cfg);
        }

        pub fn set_fullscreen(&self, fullscreen: bool) {
            self.shared.in_fullscreen.store(fullscreen, Ordering::Relaxed);
        }

        #[allow(dead_code)]
        pub fn is_vietnamese(&self) -> bool {
            self.shared.vietnamese.load(Ordering::Relaxed)
        }
    }

    impl Drop for ImeController {
        fn drop(&mut self) {
            let tid = HOOK_TID_FULL.load(Ordering::Relaxed);
            if tid != 0 {
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    #[inline]
    fn key_down(vk: VIRTUAL_KEY) -> bool {
        unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
    }

    #[inline]
    fn caps_on() -> bool {
        unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 }
    }

    fn is_browser_foreground(hwnd: HWND) -> bool {
        if hwnd.is_invalid() {
            return false;
        }
        let mut buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) as usize };
        if len == 0 || len >= buf.len() {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len]);
        cls.starts_with("Chrome_WidgetWin") || cls == "MozillaWindowClass"
    }

    fn vk_to_char(vk: u32, shift: bool, caps: bool) -> Option<char> {
        let upper = shift ^ caps;
        match vk {
            0x41..=0x5A => {
                let base = (b'a' + (vk - 0x41) as u8) as char;
                Some(if upper {
                    base.to_ascii_uppercase()
                } else {
                    base
                })
            }
            0x30..=0x39 if !shift => Some((b'0' + (vk - 0x30) as u8) as char),
            0xDB if !shift => Some('['), // VK_OEM_4
            0xDD if !shift => Some(']'), // VK_OEM_6
            0xDB if shift => Some('{'),
            0xDD if shift => Some('}'),
            0x20 => Some(' '),
            0xBA => Some(if shift { ':' } else { ';' }),
            0xBB => Some(if shift { '+' } else { '=' }),
            0xBC => Some(if shift { '<' } else { ',' }),
            0xBD => Some(if shift { '_' } else { '-' }),
            0xBE => Some(if shift { '>' } else { '.' }),
            0xBF => Some(if shift { '?' } else { '/' }),
            0xDE => Some(if shift { '"' } else { '\'' }),
            _ => None,
        }
    }

    fn send_replacement(backspaces: usize, text: &str, browser_fix: bool) {
        let mut inputs: Vec<INPUT> = Vec::with_capacity((backspaces + text.len() + 2) * 2);

        let push_vk = |list: &mut Vec<INPUT>, vk: VIRTUAL_KEY| {
            list.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: Default::default(),
                        time: 0,
                        dwExtraInfo: RUSTAMIC_IME_MAGIC,
                    },
                },
            });
            list.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: RUSTAMIC_IME_MAGIC,
                    },
                },
            });
        };

        // EVKey browser omnibox fix: dismiss Chromium inline-autocomplete highlight cleanly
        // by sending Space + Backspace before our real backspaces (zero invisible chars!).
        if browser_fix && backspaces > 0 {
            push_vk(&mut inputs, VK_SPACE);
            push_vk(&mut inputs, VK_BACK);
        }

        for _ in 0..backspaces {
            push_vk(&mut inputs, VK_BACK);
        }

        let mut utf16 = [0u16; 2];
        for ch in text.chars() {
            for &mut unit in ch.encode_utf16(&mut utf16) {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: unit,
                            dwFlags: KEYEVENTF_UNICODE,
                            time: 0,
                            dwExtraInfo: RUSTAMIC_IME_MAGIC,
                        },
                    },
                });
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: unit,
                            dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: RUSTAMIC_IME_MAGIC,
                        },
                    },
                });
            }
        }

        if !inputs.is_empty() {
            unsafe {
                let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0
            && matches!(
                wparam.0 as u32,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
            )
        {
            HOOK_TLS.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(tls) = guard.as_mut() {
                        tls.engine.reset();
                    }
                }
            });
        }
        CallNextHookEx(HHOOK::default(), code, wparam, lparam)
    }

    unsafe extern "system" fn ll_keyboard_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code < 0 {
            return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
        }
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        // Never intercept our own injected keystrokes or synthetic events!
        if (info.flags.0 & LLKHF_INJECTED.0) != 0 || info.dwExtraInfo == RUSTAMIC_IME_MAGIC {
            return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
        }

        let msg = wparam.0 as u32;
        let is_key_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_key_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if !is_key_down && !is_key_up {
            return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
        }

        let vk = info.vkCode;
        let mut swallow = false;

        HOOK_TLS.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return;
            };
            let Some(tls) = guard.as_mut() else {
                return;
            };

            if !tls.shared.enabled.load(Ordering::Relaxed) {
                tls.engine.reset();
                return;
            }

            let ctrl = key_down(VK_CONTROL) || key_down(VK_LCONTROL) || key_down(VK_RCONTROL);
            let shift = key_down(VK_SHIFT) || key_down(VK_LSHIFT) || key_down(VK_RSHIFT);
            let alt = key_down(VK_MENU) || key_down(VK_LMENU) || key_down(VK_RMENU);
            let win = key_down(VK_LWIN) || key_down(VK_RWIN);

            let is_ctrl_vk = matches!(
                vk,
                x if x == VK_CONTROL.0 as u32
                    || x == VK_LCONTROL.0 as u32
                    || x == VK_RCONTROL.0 as u32
            );
            let is_shift_vk = matches!(
                vk,
                x if x == VK_SHIFT.0 as u32
                    || x == VK_LSHIFT.0 as u32
                    || x == VK_RSHIFT.0 as u32
            );

            // Handle configurable EVKey toggle hotkey (Ctrl+Shift tap OR Alt+Z)
            let hotkey = ImeHotkey::from_u8(tls.shared.hotkey.load(Ordering::Relaxed));
            match hotkey {
                ImeHotkey::CtrlShift => {
                    if is_key_down {
                        if (is_ctrl_vk && shift) || (is_shift_vk && ctrl) {
                            if !alt && !win {
                                tls.ctrl_shift_armed = true;
                                tls.other_key_during_combo = false;
                            }
                        } else if !is_ctrl_vk && !is_shift_vk {
                            tls.other_key_during_combo = true;
                            tls.ctrl_shift_armed = false;
                        }
                    } else if is_key_up && (is_ctrl_vk || is_shift_vk) && tls.ctrl_shift_armed {
                        tls.ctrl_shift_armed = false;
                        if !tls.other_key_during_combo {
                            let next_vi = !tls.shared.vietnamese.load(Ordering::Relaxed);
                            tls.shared.vietnamese.store(next_vi, Ordering::Relaxed);
                            tls.engine.reset();
                            let _ = PostMessageW(
                                HWND(tls.notify_hwnd as *mut _),
                                tls.notify_msg,
                                WPARAM(next_vi as usize),
                                LPARAM(0),
                            );
                        }
                    }
                }
                ImeHotkey::AltZ => {
                    if is_key_down && alt && !ctrl && !win && vk == 0x5A {
                        let next_vi = !tls.shared.vietnamese.load(Ordering::Relaxed);
                        tls.shared.vietnamese.store(next_vi, Ordering::Relaxed);
                        tls.engine.reset();
                        let _ = PostMessageW(
                            HWND(tls.notify_hwnd as *mut _),
                            tls.notify_msg,
                            WPARAM(next_vi as usize),
                            LPARAM(0),
                        );
                        swallow = true;
                        return;
                    }
                }
                ImeHotkey::Off => {}
            }

            if !is_key_down {
                return;
            }

            // Skip completely when in EN mode or when fullscreen gaming auto-disable is active!
            if !tls.shared.vietnamese.load(Ordering::Relaxed)
                || (tls.shared.auto_disable_fullscreen.load(Ordering::Relaxed)
                    && tls.shared.in_fullscreen.load(Ordering::Relaxed))
            {
                tls.engine.reset();
                return;
            }

            // Ignore modifier-only presses
            if is_ctrl_vk
                || is_shift_vk
                || matches!(
                    vk,
                    x if x == VK_MENU.0 as u32
                        || x == VK_LMENU.0 as u32
                        || x == VK_RMENU.0 as u32
                        || x == VK_LWIN.0 as u32
                        || x == VK_RWIN.0 as u32
                        || x == VK_CAPITAL.0 as u32
                )
            {
                return;
            }

            // Any shortcut (Ctrl/Alt/Win + key) passes through and resets word buffer
            if ctrl || alt || win {
                tls.engine.reset();
                return;
            }

            // Reset word buffer on foreground window change
            let fg = GetForegroundWindow();
            let fg_raw = fg.0 as isize;
            if fg_raw != tls.last_fg_hwnd {
                tls.last_fg_hwnd = fg_raw;
                tls.engine.reset();
            }

            // Sync live options from shared atomics (zero lock!)
            tls.engine.set_options(tls.shared.snapshot_options());

            if vk == VK_BACK.0 as u32 {
                tls.engine.on_backspace();
                return;
            }

            // Navigation / enter / escape / tab keys finish/reset the word
            if vk == 0x0D || vk == VK_TAB.0 as u32 || vk == VK_ESCAPE.0 as u32 || (0x21..=0x2E).contains(&vk) {
                if vk == 0x0D || vk == VK_TAB.0 as u32 {
                    if let KeyAction::Replace { backspaces, text } = tls.engine.on_word_boundary(None) {
                        let bfix = tls.shared.fix_browser.load(Ordering::Relaxed)
                            && is_browser_foreground(fg);
                        send_replacement(backspaces, &text, bfix);
                    }
                } else {
                    tls.engine.reset();
                }
                return;
            }

            if let Some(ch) = vk_to_char(vk, shift, caps_on()) {
                match tls.engine.process_char(ch) {
                    KeyAction::PassThrough => {}
                    KeyAction::Replace { backspaces, text } => {
                        let bfix = tls.shared.fix_browser.load(Ordering::Relaxed)
                            && is_browser_foreground(fg);
                        send_replacement(backspaces, &text, bfix);
                        swallow = true;
                    }
                }
            } else {
                tls.engine.reset();
            }
        });

        if swallow {
            LRESULT(1)
        } else {
            CallNextHookEx(HHOOK::default(), code, wparam, lparam)
        }
    }
}

#[cfg(target_os = "windows")]
pub use win_backend::ImeController;

// Cross-platform controller stub for Linux / macOS (pure-Rust engine stays fully testable & active in UI state)
#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub struct ImeController {
    pub shared: Arc<ImeSharedState>,
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
impl ImeController {
    pub fn start(cfg: &AppConfig) -> Self {
        Self {
            shared: Arc::new(ImeSharedState::from_config(cfg)),
        }
    }

    pub fn sync_config(&self, cfg: &AppConfig) {
        self.shared.sync_from_config(cfg);
    }

    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.shared.in_fullscreen.store(fullscreen, Ordering::Relaxed);
    }

    pub fn is_vietnamese(&self) -> bool {
        self.shared.vietnamese.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_text(engine: &mut VietnameseEngine, input: &str) -> String {
        let mut out: Vec<char> = Vec::new();
        for ch in input.chars() {
            match engine.process_char(ch) {
                KeyAction::PassThrough => out.push(ch),
                KeyAction::Replace { backspaces, text } => {
                    let new_len = out.len().saturating_sub(backspaces);
                    out.truncate(new_len);
                    out.extend(text.chars());
                }
            }
        }
        out.into_iter().collect()
    }

    #[test]
    fn telex_core_vietnamese_words() {
        let mut eng = VietnameseEngine::new(ImeOptions::default());
        assert_eq!(type_text(&mut eng, "tieengs vieetj "), "tiếng việt ");
        assert_eq!(type_text(&mut eng, "dduowcj "), "được ");
        assert_eq!(type_text(&mut eng, "nguowif "), "người ");
        assert_eq!(type_text(&mut eng, "muowif "), "mười ");
        assert_eq!(type_text(&mut eng, "nuowcs "), "nước ");
        assert_eq!(type_text(&mut eng, "huowngs "), "hướng ");
        assert_eq!(type_text(&mut eng, "quow "), "quơ ");
        assert_eq!(type_text(&mut eng, "quowr "), "quở ");
        assert_eq!(type_text(&mut eng, "quocos "), "quốc ");
        assert_eq!(type_text(&mut eng, "quyeenf "), "quyền ");
        assert_eq!(type_text(&mut eng, "giaf "), "già ");
        assert_eq!(type_text(&mut eng, "gif "), "gì ");
        assert_eq!(type_text(&mut eng, "giuwxx "), "giưx "); // double x undo
        assert_eq!(type_text(&mut eng, "giuwx "), "giữ ");
        assert_eq!(type_text(&mut eng, "muaw "), "mưa ");
        assert_eq!(type_text(&mut eng, "cuawr "), "cửa ");
        assert_eq!(type_text(&mut eng, "hoawcj "), "hoặc ");
        assert_eq!(type_text(&mut eng, "xoaWns "), "xoắn ");
        assert_eq!(type_text(&mut eng, "dduwowcj "), "được ");
        assert_eq!(type_text(&mut eng, "Vieetj Nam "), "Việt Nam ");
        assert_eq!(type_text(&mut eng, "DDUOWCJ "), "ĐƯỢC ");
    }

    #[test]
    fn telex_free_tone_and_repositioning() {
        let mut eng = VietnameseEngine::new(ImeOptions::default());
        // Free-position tone & horn at end of word
        assert_eq!(type_text(&mut eng, "toans "), "toán ");
        assert_eq!(type_text(&mut eng, "dduocwj "), "được ");
        assert_eq!(type_text(&mut eng, "thuongw "), "thương ");
        assert_eq!(type_text(&mut eng, "tiengse "), "tiếng ");
        // Tone repositions when coda is typed after vowel cluster
        assert_eq!(type_text(&mut eng, "hoafn "), "hoàn ");
        assert_eq!(type_text(&mut eng, "nguoifw "), "người ");
    }

    #[test]
    fn modern_vs_classic_tone_placement() {
        let mut modern = VietnameseEngine::new(ImeOptions {
            modern_tone: true,
            ..Default::default()
        });
        assert_eq!(type_text(&mut modern, "hoaf "), "hoà ");
        assert_eq!(type_text(&mut modern, "thuyr "), "thuỷ ");
        assert_eq!(type_text(&mut modern, "khoer "), "khoẻ ");

        let mut classic = VietnameseEngine::new(ImeOptions {
            modern_tone: false,
            ..Default::default()
        });
        assert_eq!(type_text(&mut classic, "hoaf "), "hòa ");
        assert_eq!(type_text(&mut classic, "thuyr "), "thủy ");
        assert_eq!(type_text(&mut classic, "khoer "), "khỏe ");
    }

    #[test]
    fn vni_input_method() {
        let mut vni = VietnameseEngine::new(ImeOptions {
            method: ImeMethod::Vni,
            ..Default::default()
        });
        assert_eq!(type_text(&mut vni, "tie6ng1 vie6t5 "), "tiếng việt ");
        assert_eq!(type_text(&mut vni, "d9u7o7c5 "), "được ");
        assert_eq!(type_text(&mut vni, "a8n "), "ăn ");
        assert_eq!(type_text(&mut vni, "ngu7o7i2 "), "người ");
        assert_eq!(type_text(&mut vni, "ta10 "), "ta ");
    }

    #[test]
    fn evkey_double_key_undo_and_z_clear() {
        let mut eng = VietnameseEngine::new(ImeOptions::default());
        assert_eq!(type_text(&mut eng, "aaa "), "aa ");
        assert_eq!(type_text(&mut eng, "ddd "), "dd ");
        assert_eq!(type_text(&mut eng, "ass "), "as ");
        assert_eq!(type_text(&mut eng, "off "), "of ");
        assert_eq!(type_text(&mut eng, "tasz "), "ta ");
        assert_eq!(type_text(&mut eng, "ww "), "w ");
    }

    #[test]
    fn evkey_smart_english_auto_restore() {
        let mut eng = VietnameseEngine::new(ImeOptions::default());
        for word in [
            "windows",
            "software",
            "browser",
            "firefox",
            "discord",
            "water",
            "world",
            "screen",
            "frame",
            "scroll",
            "refresh",
            "delete",
            "testing",
            "class",
            "process",
            "free",
            "gift",
            "user",
        ] {
            let input = format!("{word} ");
            let expected = format!("{word} ");
            assert_eq!(
                type_text(&mut eng, &input),
                expected,
                "failed to preserve English word `{word}`"
            );
        }
    }

    #[test]
    fn backspace_keeps_buffer_in_sync() {
        let mut eng = VietnameseEngine::new(ImeOptions::default());
        let mut out: Vec<char> = Vec::new();
        for ch in "vieet".chars() {
            match eng.process_char(ch) {
                KeyAction::PassThrough => out.push(ch),
                KeyAction::Replace { backspaces, text } => {
                    out.truncate(out.len().saturating_sub(backspaces));
                    out.extend(text.chars());
                }
            }
        }
        assert_eq!(out.iter().collect::<String>(), "viêt");
        // Backspace removes 't', then type 'c' + 'j' -> "việc"
        out.pop();
        eng.on_backspace();
        for ch in "cj".chars() {
            match eng.process_char(ch) {
                KeyAction::PassThrough => out.push(ch),
                KeyAction::Replace { backspaces, text } => {
                    out.truncate(out.len().saturating_sub(backspaces));
                    out.extend(text.chars());
                }
            }
        }
        assert_eq!(out.iter().collect::<String>(), "việc");
    }
}
