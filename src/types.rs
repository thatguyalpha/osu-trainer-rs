use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameMode {
    #[default]
    Osu = 0,
    Taiko = 1,
    CatchTheBeat = 2,
    Mania = 3,
}

impl GameMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Taiko,
            2 => Self::CatchTheBeat,
            3 => Self::Mania,
            _ => Self::Osu,
        }
    }

    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorState {
    #[default]
    NotReady,
    Ready,
    GeneratingBeatmap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadBeatmapReason {
    #[default]
    NoBeatmapLoaded,
    ErrorLoadingBeatmap,
    EmptyMap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProfile {
    pub name: String,
    pub hp_is_locked: bool,
    pub cs_is_locked: bool,
    pub ar_is_locked: bool,
    pub od_is_locked: bool,
    pub locked_hp: f64,
    pub locked_cs: f64,
    pub locked_ar: f64,
    pub locked_od: f64,
    pub scale_ar: bool,
    pub scale_od: bool,
    pub force_hardrock_circlesize: bool,
    pub change_pitch: bool,
    pub no_spinners: bool,
    pub bpm_is_locked: bool,
    pub locked_bpm: i32,
    pub bpm_multiplier: f64,
}

impl UserProfile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            hp_is_locked: false,
            cs_is_locked: false,
            ar_is_locked: false,
            od_is_locked: false,
            locked_hp: 0.0,
            locked_cs: 0.0,
            locked_ar: 0.0,
            locked_od: 0.0,
            scale_ar: true,
            scale_od: true,
            force_hardrock_circlesize: false,
            change_pitch: false,
            no_spinners: false,
            bpm_is_locked: false,
            locked_bpm: 200,
            bpm_multiplier: 1.0,
        }
    }
}

/// Virtual key codes matching Windows VK_* constants and C# `System.Windows.Forms.Keys`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotkeyVk(pub u32);

impl HotkeyVk {
    pub const ALL_ACCEPTED: &'static [(u32, &'static str)] = &[
        (b'A' as u32, "A"), (b'B' as u32, "B"), (b'C' as u32, "C"), (b'D' as u32, "D"),
        (b'E' as u32, "E"), (b'F' as u32, "F"), (b'G' as u32, "G"), (b'H' as u32, "H"),
        (b'I' as u32, "I"), (b'J' as u32, "J"), (b'K' as u32, "K"), (b'L' as u32, "L"),
        (b'M' as u32, "M"), (b'N' as u32, "N"), (b'O' as u32, "O"), (b'P' as u32, "P"),
        (b'Q' as u32, "Q"), (b'R' as u32, "R"), (b'S' as u32, "S"), (b'T' as u32, "T"),
        (b'U' as u32, "U"), (b'V' as u32, "V"), (b'W' as u32, "W"), (b'X' as u32, "X"),
        (b'Y' as u32, "Y"), (b'Z' as u32, "Z"),
        (b'1' as u32, "1"), (b'2' as u32, "2"), (b'3' as u32, "3"), (b'4' as u32, "4"),
        (b'5' as u32, "5"), (b'6' as u32, "6"), (b'7' as u32, "7"), (b'8' as u32, "8"),
        (b'9' as u32, "9"), (b'0' as u32, "0"),
        (0xBD, "-"),  // VK_OEM_MINUS
        (0xBB, "="),  // VK_OEM_PLUS
        (0xDB, "["),  // VK_OEM_4
        (0xDD, "]"),  // VK_OEM_6
        (0xDC, "\\"), // VK_OEM_5
        (0xBA, ";"),  // VK_OEM_1
        (0xDE, "'"),  // VK_OEM_7
        (0xC0, "`"),  // VK_OEM_3
        (0xBC, ","),  // VK_OEM_COMMA
        (0xBE, "."),  // VK_OEM_PERIOD
        (0xBF, "/"),  // VK_OEM_2
    ];

    pub fn label(self) -> &'static str {
        Self::ALL_ACCEPTED
            .iter()
            .find(|(vk, _)| *vk == self.0)
            .map(|(_, s)| *s)
            .unwrap_or("?")
    }

    #[allow(dead_code)]
    pub fn is_accepted(vk: u32) -> bool {
        Self::ALL_ACCEPTED.iter().any(|(k, _)| *k == vk)
    }

    pub fn from_egui_key(key: egui::Key) -> Option<Self> {
        use egui::Key::*;
        let vk = match key {
            A => b'A' as u32, B => b'B' as u32, C => b'C' as u32, D => b'D' as u32,
            E => b'E' as u32, F => b'F' as u32, G => b'G' as u32, H => b'H' as u32,
            I => b'I' as u32, J => b'J' as u32, K => b'K' as u32, L => b'L' as u32,
            M => b'M' as u32, N => b'N' as u32, O => b'O' as u32, P => b'P' as u32,
            Q => b'Q' as u32, R => b'R' as u32, S => b'S' as u32, T => b'T' as u32,
            U => b'U' as u32, V => b'V' as u32, W => b'W' as u32, X => b'X' as u32,
            Y => b'Y' as u32, Z => b'Z' as u32,
            Num0 => b'0' as u32, Num1 => b'1' as u32, Num2 => b'2' as u32,
            Num3 => b'3' as u32, Num4 => b'4' as u32, Num5 => b'5' as u32,
            Num6 => b'6' as u32, Num7 => b'7' as u32, Num8 => b'8' as u32,
            Num9 => b'9' as u32,
            Minus => 0xBD,
            Equals => 0xBB,
            OpenBracket => 0xDB,
            CloseBracket => 0xDD,
            Backslash => 0xDC,
            Semicolon => 0xBA,
            Quote => 0xDE,
            Backtick => 0xC0,
            Comma => 0xBC,
            Period => 0xBE,
            Slash => 0xBF,
            _ => return None,
        };
        Some(Self(vk))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LnMeasureUnit {
    #[default]
    BeatSnap,
    Ms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FullLnSettings {
    pub gap_value: i32,
    pub gap_unit: LnMeasureUnit,
    pub min_len_value: i32,
    pub min_len_unit: LnMeasureUnit,
    pub override_existing_lns: bool,
}

impl Default for FullLnSettings {
    fn default() -> Self {
        Self {
            gap_value: 4,
            gap_unit: LnMeasureUnit::BeatSnap,
            min_len_value: 4,
            min_len_unit: LnMeasureUnit::BeatSnap,
            override_existing_lns: true,
        }
    }
}

impl FullLnSettings {
    pub fn sanitized(mut self) -> Self {
        self.gap_value = match self.gap_unit {
            LnMeasureUnit::BeatSnap => self.gap_value.clamp(1, 1000),
            LnMeasureUnit::Ms => self.gap_value.clamp(0, 1000),
        };
        self.min_len_value = match self.min_len_unit {
            LnMeasureUnit::BeatSnap => self.min_len_value.clamp(1, 1000),
            LnMeasureUnit::Ms => self.min_len_value.clamp(0, 1000),
        };
        self
    }

    pub fn format_unit_value(value: i32, unit: LnMeasureUnit) -> String {
        match unit {
            LnMeasureUnit::BeatSnap => format!("1/{}", value.max(1)),
            LnMeasureUnit::Ms => format!("{}ms", value.max(0)),
        }
    }

    pub fn format_compact_token(prefix: &str, value: i32, unit: LnMeasureUnit) -> String {
        match unit {
            LnMeasureUnit::BeatSnap => format!("{prefix}{}", value.max(1)),
            LnMeasureUnit::Ms => format!("{prefix}{}ms", value.max(0)),
        }
    }

    pub fn summary(self) -> String {
        let mode = if self.override_existing_lns { "FLN" } else { "INV" };
        format!(
            "{mode} ({}, {})",
            Self::format_unit_value(self.gap_value, self.gap_unit),
            Self::format_unit_value(self.min_len_value, self.min_len_unit),
        )
    }

    pub fn diff_suffix(self) -> String {
        let s = self.sanitized();
        let mut out = if s.override_existing_lns {
            " FLN".to_string()
        } else {
            " INV".to_string()
        };
        if s.gap_unit != LnMeasureUnit::BeatSnap || s.gap_value != 4 {
            out.push(' ');
            out.push_str(&Self::format_compact_token("BG", s.gap_value, s.gap_unit));
        }
        if s.min_len_unit != LnMeasureUnit::BeatSnap || s.min_len_value != 4 {
            out.push(' ');
            out.push_str(&Self::format_compact_token("ML", s.min_len_value, s.min_len_unit));
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub songs_folder: String,
    pub no_spinners: bool,
    pub no_lns: bool,
    pub full_ln: bool,
    pub full_ln_settings: FullLnSettings,
    pub no_sv: bool,
    pub change_pitch: bool,
    pub high_ar_od_message_shown: bool,
    pub do_not_check_for_updates: bool,
    pub hp_locked_state: bool,
    pub cs_locked_state: bool,
    pub ar_locked_state: bool,
    pub od_locked_state: bool,
    pub locked_hp_setting: f64,
    pub locked_cs_setting: f64,
    pub locked_ar_setting: f64,
    pub locked_od_setting: f64,
    pub bpm_locked_state: bool,
    pub locked_bpm_setting: i32,
    pub hotkey_create_map: HotkeyVk,
    pub hotkey_profile_1: HotkeyVk,
    pub hotkey_profile_2: HotkeyVk,
    pub hotkey_profile_3: HotkeyVk,
    pub hotkey_profile_4: HotkeyVk,
    pub high_quality_mp3s: bool,
    pub bpm_rate: f64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            songs_folder: String::new(),
            no_spinners: false,
            no_lns: false,
            full_ln: false,
            full_ln_settings: FullLnSettings::default(),
            no_sv: false,
            change_pitch: false,
            high_ar_od_message_shown: false,
            do_not_check_for_updates: false,
            hp_locked_state: false,
            cs_locked_state: false,
            ar_locked_state: false,
            od_locked_state: false,
            locked_hp_setting: 4.0,
            locked_cs_setting: 4.0,
            locked_ar_setting: 9.0,
            locked_od_setting: 8.0,
            bpm_locked_state: false,
            locked_bpm_setting: 200,
            hotkey_create_map: HotkeyVk(b'X' as u32),
            hotkey_profile_1: HotkeyVk(b'A' as u32),
            hotkey_profile_2: HotkeyVk(b'S' as u32),
            hotkey_profile_3: HotkeyVk(b'D' as u32),
            hotkey_profile_4: HotkeyVk(b'F' as u32),
            high_quality_mp3s: false,
            bpm_rate: 1.0,
        }
    }
}

impl AppSettings {
    pub fn hotkeys_array(&self) -> [HotkeyVk; 5] {
        [
            self.hotkey_create_map,
            self.hotkey_profile_1,
            self.hotkey_profile_2,
            self.hotkey_profile_3,
            self.hotkey_profile_4,
        ]
    }

    pub fn set_hotkeys_array(&mut self, keys: [HotkeyVk; 5]) {
        self.hotkey_create_map = keys[0];
        self.hotkey_profile_1 = keys[1];
        self.hotkey_profile_2 = keys[2];
        self.hotkey_profile_3 = keys[3];
        self.hotkey_profile_4 = keys[4];
    }
}

#[derive(Debug, Clone)]
pub struct UnusedMp3Entry {
    pub relative_path: String,
    pub full_path: PathBuf,
    pub created_date: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    CreateMap,
    RunProfile(usize),
}

/// Exact color palette from C# `Colors.cs` and `MainForm.Designer.cs`.
#[allow(dead_code)]
pub mod colors {
    use egui::Color32;

    pub const FORM_BG: Color32 = Color32::from_rgb(38, 35, 53);
    pub const TITLE_BAR_BG: Color32 = Color32::from_rgb(36, 27, 47);
    pub const EXTRAS_BG: Color32 = Color32::from_rgb(31, 29, 44);
    pub const TEXT_BOX_BG: Color32 = Color32::from_rgb(36, 24, 38);
    pub const INPUT_DARK_BG: Color32 = Color32::from_rgb(23, 16, 25);
    pub const TEXT_BOX_FG: Color32 = Color32::from_rgb(224, 224, 224);
    pub const READ_ONLY_BG: Color32 = Color32::from_rgb(38, 35, 53);
    pub const READ_ONLY_FG: Color32 = Color32::from_rgb(192, 192, 192);
    pub const DISABLED: Color32 = Color32::from_rgb(136, 134, 144);
    pub const CONTROL_DARK: Color32 = Color32::from_rgb(160, 160, 160);
    pub const MUTED_TEXT: Color32 = Color32::from_rgb(90, 90, 134);

    pub const EASIER: Color32 = Color32::from_rgb(114, 241, 184);

    pub const DIFFICULTY_EASY: Color32 = Color32::from_rgb(136, 179, 0);
    pub const DIFFICULTY_NORMAL: Color32 = Color32::from_rgb(102, 204, 255);
    pub const DIFFICULTY_HARD: Color32 = Color32::from_rgb(255, 204, 34);
    pub const DIFFICULTY_INSANE: Color32 = Color32::from_rgb(255, 102, 170);
    pub const DIFFICULTY_EXPERT: Color32 = Color32::from_rgb(170, 136, 255);
    pub const DIFFICULTY_EXPERT_PLUS: Color32 = Color32::from_rgb(23, 22, 28);

    pub const SALMON: Color32 = Color32::from_rgb(249, 126, 114);
    pub const PALE_BLUE: Color32 = Color32::from_rgb(167, 154, 233);
    pub const ACCENT_RED: Color32 = Color32::from_rgb(254, 68, 80);
    pub const ACCENT_PINK: Color32 = Color32::from_rgb(243, 114, 185);
    pub const ACCENT_PINK_2: Color32 = Color32::from_rgb(197, 51, 131);
    pub const MAGENTA: Color32 = Color32::from_rgb(255, 0, 255);

    pub const MEDIUM_PURPLE: Color32 = Color32::from_rgb(147, 112, 219);
    pub const STEEL_BLUE: Color32 = Color32::from_rgb(70, 130, 180);
    pub const DARK_GOLDENROD: Color32 = Color32::from_rgb(184, 134, 11);
    pub const SPRING_GREEN: Color32 = Color32::from_rgb(0, 255, 127);
    pub const PLUM: Color32 = Color32::from_rgb(221, 160, 221);
    pub const FIREBRICK: Color32 = Color32::from_rgb(178, 34, 34);
    pub const DODGER_BLUE: Color32 = Color32::from_rgb(30, 144, 255);

    pub const CLOSE_HOVER: Color32 = Color32::from_rgb(232, 17, 35);
    pub const CLOSE_DOWN: Color32 = Color32::from_rgb(139, 10, 20);

    pub const SLIDER_BODY: Color32 = Color32::from_rgb(36, 27, 47);
    pub const SLIDER_NIPPLE: Color32 = Color32::from_rgb(240, 240, 255);
    pub const SLIDER_NIPPLE_IDLE: Color32 = Color32::from_rgb(128, 128, 255);

    pub const CHECK_ACTIVE: Color32 = Color32::from_rgb(255, 102, 170);
    pub const CHECK_HOVER: Color32 = Color32::from_rgb(255, 221, 238);
    pub const CHECK_HOVER_FILL: Color32 = Color32::from_rgba_unmultiplied_const(192, 22, 123, 172);

    pub const HOTKEY_TITLE_BG: Color32 = Color32::from_rgb(43, 32, 56);
    pub const HOTKEY_PANEL_BG: Color32 = Color32::from_rgb(48, 44, 67);
    pub const HOTKEY_YELLOW: Color32 = Color32::from_rgb(241, 250, 140);

    pub const SAVE_FADE_START: Color32 = Color32::from_rgb(71, 115, 66);
    pub const SAVE_FADE_END: Color32 = Color32::from_rgb(45, 42, 63);

    pub fn get_difficulty_color(stars: f32) -> Color32 {
        if stars < 2.0 {
            DIFFICULTY_EASY
        } else if stars < 2.7 {
            DIFFICULTY_NORMAL
        } else if stars < 4.0 {
            DIFFICULTY_HARD
        } else if stars < 5.3 {
            DIFFICULTY_INSANE
        } else if stars < 6.5 {
            DIFFICULTY_EXPERT
        } else {
            DIFFICULTY_EXPERT_PLUS
        }
    }
}

pub fn format_file_size(len: u64) -> String {
    const SIZES: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut order = 0usize;
    let mut value = len as f64;
    while value >= 1024.0 && order < SIZES.len() - 1 {
        order += 1;
        value /= 1024.0;
    }
    let formatted = format!("{value:.2}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} {}", SIZES[order])
}

pub fn normalize_filename_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' | '*' | '\\' | '/' | '?' | '<' | '>' | '|' | ':' => {}
            _ => out.push(c),
        }
    }
    out
}

pub fn quantize(value: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return value;
    }
    let shifted = value + step / 2.0;
    let steps = (shifted / step) as i64;
    // Avoid floating point drift like 0.30000000000000004
    let raw = steps as f64 * step;
    (raw * 10000.0).round() / 10000.0
}

pub fn format_decimal_trim(value: f64, max_decimals: usize) -> String {
    let formatted = format!("{value:.max_decimals$}");
    if formatted.contains('.') {
        formatted
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    } else {
        formatted
    }
}

pub fn format_decimal_fixed(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}")
}
