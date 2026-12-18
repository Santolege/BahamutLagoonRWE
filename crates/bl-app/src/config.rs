use minifb::Key;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    English,
    Russian,
    Ukrainian,
    RussianChiefNet,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
            Self::Ukrainian => "uk",
            Self::RussianChiefNet => "ru_chiefnet",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Русский (RWE)",
            Self::Ukrainian => "Українська (RWE)",
            Self::RussianChiefNet => "Русский (Chief-Net)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScalePreset {
    X2,
    X3,
    X4,
    X5,
}

impl ScalePreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::X2 => "512x448 (2x)",
            Self::X3 => "768x672 (3x)",
            Self::X4 => "1024x896 (4x)",
            Self::X5 => "1280x1120 (5x)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::X2 => Self::X3,
            Self::X3 => Self::X4,
            Self::X4 => Self::X5,
            Self::X5 => Self::X2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmoothingMode {
    Nearest,
    Bilinear,
    CrtScanlines,
}

impl SmoothingMode {
    pub fn next(self) -> Self {
        match self {
            Self::Nearest => Self::Bilinear,
            Self::Bilinear => Self::CrtScanlines,
            Self::CrtScanlines => Self::Nearest,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBindings {
    pub up: String,
    pub down: String,
    pub left: String,
    pub right: String,
    pub a: String,
    pub b: String,
    pub x: String,
    pub y: String,
    pub l: String,
    pub r: String,
    pub start: String,
    pub select: String,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            up: "Up".into(),
            down: "Down".into(),
            left: "Left".into(),
            right: "Right".into(),
            a: "X".into(),
            b: "Z".into(),
            x: "V".into(),
            y: "C".into(),
            l: "Q".into(),
            r: "E".into(),
            start: "Enter".into(),
            select: "RightShift".into(),
        }
    }
}

impl KeyBindings {
    pub fn get_by_index(&self, idx: usize) -> (&'static str, &str) {
        match idx {
            0 => ("Up", &self.up),
            1 => ("Down", &self.down),
            2 => ("Left", &self.left),
            3 => ("Right", &self.right),
            4 => ("A", &self.a),
            5 => ("B", &self.b),
            6 => ("X", &self.x),
            7 => ("Y", &self.y),
            8 => ("L", &self.l),
            9 => ("R", &self.r),
            10 => ("Start", &self.start),
            _ => ("Select", &self.select),
        }
    }

    pub fn set_by_index(&mut self, idx: usize, name: String) {
        match idx {
            0 => self.up = name,
            1 => self.down = name,
            2 => self.left = name,
            3 => self.right = name,
            4 => self.a = name,
            5 => self.b = name,
            6 => self.x = name,
            7 => self.y = name,
            8 => self.l = name,
            9 => self.r = name,
            10 => self.start = name,
            _ => self.select = name,
        }
    }
}

pub fn key_to_name(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Up => "Up", Key::Down => "Down", Key::Left => "Left", Key::Right => "Right",
        Key::A => "A", Key::B => "B", Key::C => "C", Key::D => "D", Key::E => "E",
        Key::F => "F", Key::G => "G", Key::H => "H", Key::I => "I", Key::J => "J",
        Key::K => "K", Key::L => "L", Key::M => "M", Key::N => "N", Key::O => "O",
        Key::P => "P", Key::Q => "Q", Key::R => "R", Key::S => "S", Key::T => "T",
        Key::U => "U", Key::V => "V", Key::W => "W", Key::X => "X", Key::Y => "Y",
        Key::Z => "Z",
        Key::Key0 => "0", Key::Key1 => "1", Key::Key2 => "2", Key::Key3 => "3",
        Key::Key4 => "4", Key::Key5 => "5", Key::Key6 => "6", Key::Key7 => "7",
        Key::Key8 => "8", Key::Key9 => "9",
        Key::Space => "Space", Key::Enter => "Enter", Key::Tab => "Tab",
        Key::LeftShift => "LeftShift", Key::RightShift => "RightShift",
        Key::LeftCtrl => "LeftCtrl", Key::RightCtrl => "RightCtrl",
        Key::LeftAlt => "LeftAlt", Key::RightAlt => "RightAlt",
        Key::Backslash => "Backslash", Key::Slash => "Slash",
        Key::Comma => "Comma", Key::Period => "Period", Key::Semicolon => "Semicolon",
        Key::NumPad0 => "Num0", Key::NumPad1 => "Num1", Key::NumPad2 => "Num2",
        Key::NumPad3 => "Num3", Key::NumPad4 => "Num4", Key::NumPad5 => "Num5",
        Key::NumPad6 => "Num6", Key::NumPad7 => "Num7", Key::NumPad8 => "Num8",
        Key::NumPad9 => "Num9",
        _ => return None,
    })
}

pub fn name_to_key(name: &str) -> Option<Key> {
    Some(match name {
        "Up" => Key::Up, "Down" => Key::Down, "Left" => Key::Left, "Right" => Key::Right,
        "A" => Key::A, "B" => Key::B, "C" => Key::C, "D" => Key::D, "E" => Key::E,
        "F" => Key::F, "G" => Key::G, "H" => Key::H, "I" => Key::I, "J" => Key::J,
        "K" => Key::K, "L" => Key::L, "M" => Key::M, "N" => Key::N, "O" => Key::O,
        "P" => Key::P, "Q" => Key::Q, "R" => Key::R, "S" => Key::S, "T" => Key::T,
        "U" => Key::U, "V" => Key::V, "W" => Key::W, "X" => Key::X, "Y" => Key::Y,
        "Z" => Key::Z,
        "0" => Key::Key0, "1" => Key::Key1, "2" => Key::Key2, "3" => Key::Key3,
        "4" => Key::Key4, "5" => Key::Key5, "6" => Key::Key6, "7" => Key::Key7,
        "8" => Key::Key8, "9" => Key::Key9,
        "Space" => Key::Space, "Enter" => Key::Enter, "Tab" => Key::Tab,
        "LeftShift" => Key::LeftShift, "RightShift" => Key::RightShift,
        "LeftCtrl" => Key::LeftCtrl, "RightCtrl" => Key::RightCtrl,
        "LeftAlt" => Key::LeftAlt, "RightAlt" => Key::RightAlt,
        "Backslash" => Key::Backslash, "Slash" => Key::Slash,
        "Comma" => Key::Comma, "Period" => Key::Period, "Semicolon" => Key::Semicolon,
        "Num0" => Key::NumPad0, "Num1" => Key::NumPad1, "Num2" => Key::NumPad2,
        "Num3" => Key::NumPad3, "Num4" => Key::NumPad4, "Num5" => Key::NumPad5,
        "Num6" => Key::NumPad6, "Num7" => Key::NumPad7, "Num8" => Key::NumPad8,
        "Num9" => Key::NumPad9,
        _ => return None,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomWramCheat {
    pub name: String,
    pub wram_offset: u32,
    pub value: u8,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub language: Language,
    pub scale: ScalePreset,
    pub smoothing: SmoothingMode,
    pub volume: u8,
    #[serde(default)]
    pub arranged_music: bool,
    #[serde(default = "full_volume")]
    pub music_volume: u8,
    #[serde(default = "full_volume")]
    pub effects_volume: u8,
    pub muted: bool,
    #[serde(default)]
    pub keys: KeyBindings,
    pub mouse_menu: bool,
    pub gamepad_enabled: bool,
    pub ra_username: String,
    pub ra_token: String,
    pub ra_hardcore: bool,
    pub ra_enabled: bool,
    // Cheats (published Bahamut Lagoon SNES PAR WRAM codes + speed controls)
    #[serde(default)]
    pub cheat_inf_gold: bool,       // 7E:8016..8018 = 7F 96 98 (9,999,999 Gold)
    #[serde(default)]
    pub cheat_byuu_hp: bool,        // 7E:2105..2106 = 0F 27 (9999 HP)
    #[serde(default)]
    pub cheat_byuu_mp: bool,        // 7E:2109..210A = E7 03 (999 MP)
    #[serde(default)]
    pub cheat_byuu_exp: bool,       // 7E:2725..2727 = 7F 96 98 (Max EXP)
    #[serde(default)]
    pub cheat_dragon_hp: bool,      // 7E:2905..2906 = 0F 27 (Salamander 9999 HP)
    #[serde(default)]
    pub cheat_dragon_exp: bool,     // 7E:29A5..29A7 = 7F 96 98 (Salamander Max EXP)
    #[serde(default)]
    pub cheat_turbo_2x: bool,
    #[serde(default)]
    pub cheat_turbo_4x: bool,
    #[serde(default)]
    pub cheat_slow_mo: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::English,
            scale: ScalePreset::X4,
            smoothing: SmoothingMode::Nearest,
            volume: 85,
            arranged_music:false,
            music_volume: 100,
            effects_volume: 100,
            muted: false,
            keys: KeyBindings::default(),
            mouse_menu: true,
            gamepad_enabled: true,
            ra_username: String::new(),
            ra_token: String::new(),
            ra_hardcore: false,
            ra_enabled: true,
            cheat_inf_gold: false,
            cheat_byuu_hp: false,
            cheat_byuu_mp: false,
            cheat_byuu_exp: false,
            cheat_dragon_hp: false,
            cheat_dragon_exp: false,
            cheat_turbo_2x: false,
            cheat_turbo_4x: false,
            cheat_slow_mo: false,
        }
    }
}

fn full_volume() -> u8 { 100 }

impl AppConfig {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
