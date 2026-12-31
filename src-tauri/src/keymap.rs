//! Key names stored in the config (`KeyboardEvent.code`, i.e. the physical key position) and
//! their virtual key codes on macOS (`kVK_*` in Carbon's Events.h) and Windows (`VK_*`).
//! Ported from the FM-1 runner.

use crate::tf;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Cmd,
}

impl Modifier {
    pub const ALL: [Modifier; 4] = [
        Modifier::Ctrl,
        Modifier::Alt,
        Modifier::Shift,
        Modifier::Cmd,
    ];

    /// macOS key code of the left-hand modifier key.
    pub fn mac_code(self) -> u16 {
        match self {
            Modifier::Ctrl => 0x3B,
            Modifier::Alt => 0x3A,
            Modifier::Shift => 0x38,
            Modifier::Cmd => 0x37,
        }
    }
}

const MAC_CODES: &[(&str, u16)] = &[
    // Letters
    ("KeyA", 0x00),
    ("KeyS", 0x01),
    ("KeyD", 0x02),
    ("KeyF", 0x03),
    ("KeyH", 0x04),
    ("KeyG", 0x05),
    ("KeyZ", 0x06),
    ("KeyX", 0x07),
    ("KeyC", 0x08),
    ("KeyV", 0x09),
    ("KeyB", 0x0B),
    ("KeyQ", 0x0C),
    ("KeyW", 0x0D),
    ("KeyE", 0x0E),
    ("KeyR", 0x0F),
    ("KeyY", 0x10),
    ("KeyT", 0x11),
    ("KeyO", 0x1F),
    ("KeyU", 0x20),
    ("KeyI", 0x22),
    ("KeyP", 0x23),
    ("KeyL", 0x25),
    ("KeyJ", 0x26),
    ("KeyK", 0x28),
    ("KeyN", 0x2D),
    ("KeyM", 0x2E),
    // Digits
    ("Digit1", 0x12),
    ("Digit2", 0x13),
    ("Digit3", 0x14),
    ("Digit4", 0x15),
    ("Digit6", 0x16),
    ("Digit5", 0x17),
    ("Digit9", 0x19),
    ("Digit7", 0x1A),
    ("Digit8", 0x1C),
    ("Digit0", 0x1D),
    // Function keys
    ("F1", 0x7A),
    ("F2", 0x78),
    ("F3", 0x63),
    ("F4", 0x76),
    ("F5", 0x60),
    ("F6", 0x61),
    ("F7", 0x62),
    ("F8", 0x64),
    ("F9", 0x65),
    ("F10", 0x6D),
    ("F11", 0x67),
    ("F12", 0x6F),
    ("F13", 0x69),
    ("F14", 0x6B),
    ("F15", 0x71),
    ("F16", 0x6A),
    ("F17", 0x40),
    ("F18", 0x4F),
    ("F19", 0x50),
    ("F20", 0x5A),
    // Navigation and editing
    ("Space", 0x31),
    ("Enter", 0x24),
    ("Tab", 0x30),
    ("Escape", 0x35),
    ("Backspace", 0x33),
    ("Delete", 0x75),
    ("ArrowLeft", 0x7B),
    ("ArrowRight", 0x7C),
    ("ArrowUp", 0x7E),
    ("ArrowDown", 0x7D),
    ("Home", 0x73),
    ("End", 0x77),
    ("PageUp", 0x74),
    ("PageDown", 0x79),
    // Symbols (US positions) and JIS keys
    ("Minus", 0x1B),
    ("Equal", 0x18),
    ("BracketLeft", 0x21),
    ("BracketRight", 0x1E),
    ("Backslash", 0x2A),
    ("Semicolon", 0x29),
    ("Quote", 0x27),
    ("Backquote", 0x32),
    ("Comma", 0x2B),
    ("Period", 0x2F),
    ("Slash", 0x2C),
    ("IntlYen", 0x5D),
    ("IntlRo", 0x5E),
    ("Lang1", 0x68),
    ("Lang2", 0x66),
    // Numeric keypad
    ("Numpad0", 0x52),
    ("Numpad1", 0x53),
    ("Numpad2", 0x54),
    ("Numpad3", 0x55),
    ("Numpad4", 0x56),
    ("Numpad5", 0x57),
    ("Numpad6", 0x58),
    ("Numpad7", 0x59),
    ("Numpad8", 0x5B),
    ("Numpad9", 0x5C),
    ("NumpadAdd", 0x45),
    ("NumpadSubtract", 0x4E),
    ("NumpadMultiply", 0x43),
    ("NumpadDivide", 0x4B),
    ("NumpadDecimal", 0x41),
    ("NumpadEnter", 0x4C),
    ("NumpadEqual", 0x51),
    // The keypad Clear key (⌧) of Apple keyboards; browsers report it as "NumLock".
    ("NumLock", 0x47),
    // Modifiers on their own (for bindings that hold a modifier)
    ("ShiftLeft", 0x38),
    ("ControlLeft", 0x3B),
    ("AltLeft", 0x3A),
    ("MetaLeft", 0x37),
];

/// Windows virtual-key code (`VK_*`) and whether `KEYEVENTF_EXTENDEDKEY` is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WinKey {
    pub vk: u16,
    pub extended: bool,
    /// Physical PS/2 Set 1 scan code for layout-dependent keys (symbols / JIS keys).
    /// When set, Windows resolves the virtual-key code via `MapVirtualKeyExW(MAPVK_VSC_TO_VK_EX)`
    /// against the foreground window's keyboard layout so physical `KeyboardEvent.code` matches
    /// on both US and JIS keyboards.
    pub scan: Option<u16>,
}

impl WinKey {
    pub const fn std(vk: u16) -> Self {
        WinKey {
            vk,
            extended: false,
            scan: None,
        }
    }
    pub const fn ext(vk: u16) -> Self {
        WinKey {
            vk,
            extended: true,
            scan: None,
        }
    }
    pub const fn with_scan(vk: u16, scan: u16) -> Self {
        WinKey {
            vk,
            extended: false,
            scan: Some(scan),
        }
    }
}

const VK_ABNT_C1: u16 = 0xC1;

/// Resolves `(vk, scan)` for Windows `SendInput` using layout-aware mapping functions.
/// For keys with a physical `scan` code, translates the scan code to the active layout's virtual
/// key (falling back to `key.vk` if translation returns 0, or if it returns `VK_ABNT_C1` on a
/// layout where that virtual key maps to no character) and keeps the physical `scan` code.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn resolve_win_key(
    key: WinKey,
    map_vsc_to_vk: impl Fn(u32) -> u32,
    map_vk_to_vsc: impl Fn(u32) -> u32,
    map_vk_to_char: impl Fn(u32) -> u32,
) -> (u16, u16) {
    if let Some(sc) = key.scan {
        let mapped = map_vsc_to_vk(sc as u32) as u16;
        let unmapped_abnt = mapped == VK_ABNT_C1 && map_vk_to_char(mapped as u32) == 0;
        let vk = if mapped != 0 && !unmapped_abnt {
            mapped
        } else {
            key.vk
        };
        (vk, sc)
    } else {
        let sc = map_vk_to_vsc(key.vk as u32) as u16;
        (key.vk, sc)
    }
}

/// Keys in `MAC_CODES` that have no Windows virtual-key counterpart.
#[cfg(test)]
pub const WIN_UNSUPPORTED: &[&str] = &["NumpadEqual", "NumLock"];

const WIN_CODES: &[(&str, WinKey)] = &[
    // Letters ('A'..='Z')
    ("KeyA", WinKey::std(0x41)),
    ("KeyB", WinKey::std(0x42)),
    ("KeyC", WinKey::std(0x43)),
    ("KeyD", WinKey::std(0x44)),
    ("KeyE", WinKey::std(0x45)),
    ("KeyF", WinKey::std(0x46)),
    ("KeyG", WinKey::std(0x47)),
    ("KeyH", WinKey::std(0x48)),
    ("KeyI", WinKey::std(0x49)),
    ("KeyJ", WinKey::std(0x4A)),
    ("KeyK", WinKey::std(0x4B)),
    ("KeyL", WinKey::std(0x4C)),
    ("KeyM", WinKey::std(0x4D)),
    ("KeyN", WinKey::std(0x4E)),
    ("KeyO", WinKey::std(0x4F)),
    ("KeyP", WinKey::std(0x50)),
    ("KeyQ", WinKey::std(0x51)),
    ("KeyR", WinKey::std(0x52)),
    ("KeyS", WinKey::std(0x53)),
    ("KeyT", WinKey::std(0x54)),
    ("KeyU", WinKey::std(0x55)),
    ("KeyV", WinKey::std(0x56)),
    ("KeyW", WinKey::std(0x57)),
    ("KeyX", WinKey::std(0x58)),
    ("KeyY", WinKey::std(0x59)),
    ("KeyZ", WinKey::std(0x5A)),
    // Digits ('0'..='9')
    ("Digit0", WinKey::std(0x30)),
    ("Digit1", WinKey::std(0x31)),
    ("Digit2", WinKey::std(0x32)),
    ("Digit3", WinKey::std(0x33)),
    ("Digit4", WinKey::std(0x34)),
    ("Digit5", WinKey::std(0x35)),
    ("Digit6", WinKey::std(0x36)),
    ("Digit7", WinKey::std(0x37)),
    ("Digit8", WinKey::std(0x38)),
    ("Digit9", WinKey::std(0x39)),
    // Function keys (VK_F1..=VK_F20)
    ("F1", WinKey::std(0x70)),
    ("F2", WinKey::std(0x71)),
    ("F3", WinKey::std(0x72)),
    ("F4", WinKey::std(0x73)),
    ("F5", WinKey::std(0x74)),
    ("F6", WinKey::std(0x75)),
    ("F7", WinKey::std(0x76)),
    ("F8", WinKey::std(0x77)),
    ("F9", WinKey::std(0x78)),
    ("F10", WinKey::std(0x79)),
    ("F11", WinKey::std(0x7A)),
    ("F12", WinKey::std(0x7B)),
    ("F13", WinKey::std(0x7C)),
    ("F14", WinKey::std(0x7D)),
    ("F15", WinKey::std(0x7E)),
    ("F16", WinKey::std(0x7F)),
    ("F17", WinKey::std(0x80)),
    ("F18", WinKey::std(0x81)),
    ("F19", WinKey::std(0x82)),
    ("F20", WinKey::std(0x83)),
    // Navigation and editing
    ("Space", WinKey::std(0x20)),
    ("Enter", WinKey::std(0x0D)),
    ("Tab", WinKey::std(0x09)),
    ("Escape", WinKey::std(0x1B)),
    ("Backspace", WinKey::std(0x08)),
    ("Delete", WinKey::ext(0x2E)),
    ("ArrowLeft", WinKey::ext(0x25)),
    ("ArrowRight", WinKey::ext(0x27)),
    ("ArrowUp", WinKey::ext(0x26)),
    ("ArrowDown", WinKey::ext(0x28)),
    ("Home", WinKey::ext(0x24)),
    ("End", WinKey::ext(0x23)),
    ("PageUp", WinKey::ext(0x21)),
    ("PageDown", WinKey::ext(0x22)),
    // Symbols (physical PS/2 Set 1 scan codes so US and JIS layouts both send the pressed key)
    ("Minus", WinKey::with_scan(0xBD, 0x0C)), // VK_OEM_MINUS
    ("Equal", WinKey::with_scan(0xBB, 0x0D)), // VK_OEM_PLUS (US) / VK_OEM_7 ^ (JIS)
    ("BracketLeft", WinKey::with_scan(0xDB, 0x1A)), // VK_OEM_4 [ (US) / VK_OEM_3 @ (JIS)
    ("BracketRight", WinKey::with_scan(0xDD, 0x1B)), // VK_OEM_6 ] (US) / VK_OEM_4 [ (JIS)
    ("Backslash", WinKey::with_scan(0xDC, 0x2B)), // VK_OEM_5 \ (US) / VK_OEM_6 ] (JIS)
    ("Semicolon", WinKey::with_scan(0xBA, 0x27)), // VK_OEM_1 ; (US) / VK_OEM_PLUS ; (JIS)
    ("Quote", WinKey::with_scan(0xDE, 0x28)), // VK_OEM_7 ' (US) / VK_OEM_1 : (JIS)
    ("Backquote", WinKey::with_scan(0xC0, 0x29)), // VK_OEM_3 ` (US) / VK_OEM_AUTO (JIS)
    ("Comma", WinKey::with_scan(0xBC, 0x33)), // VK_OEM_COMMA
    ("Period", WinKey::with_scan(0xBE, 0x34)), // VK_OEM_PERIOD
    ("Slash", WinKey::with_scan(0xBF, 0x35)), // VK_OEM_2
    ("IntlYen", WinKey::with_scan(0xDC, 0x7D)), // VK_OEM_5 ¥ (JIS)
    ("IntlRo", WinKey::with_scan(0xE2, 0x73)), // VK_OEM_102 \ _ (JIS)
    ("Lang1", WinKey::std(0x16)),             // VK_IME_ON
    ("Lang2", WinKey::std(0x1A)),             // VK_IME_OFF
    // Numeric keypad (NumpadEnter is VK_RETURN with KEYEVENTF_EXTENDEDKEY; NumpadEqual is unsupported)
    ("Numpad0", WinKey::std(0x60)),
    ("Numpad1", WinKey::std(0x61)),
    ("Numpad2", WinKey::std(0x62)),
    ("Numpad3", WinKey::std(0x63)),
    ("Numpad4", WinKey::std(0x64)),
    ("Numpad5", WinKey::std(0x65)),
    ("Numpad6", WinKey::std(0x66)),
    ("Numpad7", WinKey::std(0x67)),
    ("Numpad8", WinKey::std(0x68)),
    ("Numpad9", WinKey::std(0x69)),
    ("NumpadAdd", WinKey::std(0x6B)),
    ("NumpadSubtract", WinKey::std(0x6D)),
    ("NumpadMultiply", WinKey::std(0x6A)),
    ("NumpadDivide", WinKey::ext(0x6F)),
    ("NumpadDecimal", WinKey::std(0x6E)),
    ("NumpadEnter", WinKey::ext(0x0D)),
    // Modifiers on their own (for bindings that hold a modifier)
    ("ShiftLeft", WinKey::std(0xA0)),   // VK_LSHIFT
    ("ControlLeft", WinKey::std(0xA2)), // VK_LCONTROL
    ("AltLeft", WinKey::std(0xA4)),     // VK_LMENU
    ("MetaLeft", WinKey::ext(0x5B)),    // VK_LWIN
];

pub fn mac_code(key: &str) -> Option<u16> {
    MAC_CODES.iter().find(|(k, _)| *k == key).map(|(_, c)| *c)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn win_code(key: &str) -> Option<WinKey> {
    WIN_CODES.iter().find(|(k, _)| *k == key).map(|(_, c)| *c)
}

/// Looks up the key name from a macOS virtual-key code (used by Windows `sender::post` to translate
/// `KeyEvent.code` created by `engine`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn name_from_mac_code(code: u16) -> Option<&'static str> {
    MAC_CODES.iter().find(|(_, c)| *c == code).map(|(k, _)| *k)
}

/// Whether a macOS virtual-key code is a key of the numeric keypad.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_numpad_mac_code(code: u16) -> bool {
    name_from_mac_code(code).is_some_and(|name| name.starts_with("Numpad"))
}

/// Translates a macOS virtual-key code into a Windows virtual-key code.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn win_from_mac_code(code: u16) -> Result<WinKey, String> {
    let Some(name) = name_from_mac_code(code) else {
        return Err(tf!(
            "このOSでは送信できないキーです: {}",
            format!("0x{code:02X}")
        ));
    };
    win_code(name).ok_or_else(|| tf!("このOSでは送信できないキーです: {name}"; name = name))
}

/// Whether the keyboard is a Japanese (JIS) one, where some keys carry other characters than on a
/// US keyboard. Only the names on screen depend on it: keys are stored and sent by position.
#[cfg(target_os = "macos")]
pub fn is_jis_keyboard() -> bool {
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn LMGetKbdType() -> u8;
        fn KBGetLayoutType(keyboard_type: i16) -> u32;
    }
    /// `kKeyboardJIS` ('JIS ').
    const KEYBOARD_JIS: u32 = u32::from_be_bytes(*b"JIS ");
    // SAFETY: both only read the type of the keyboard used last.
    unsafe { KBGetLayoutType(i16::from(LMGetKbdType())) == KEYBOARD_JIS }
}

#[cfg(target_os = "windows")]
pub fn is_jis_keyboard() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VSC_TO_VK_EX, MapVirtualKeyW};
    // The same lookup the sender uses: "[" and "]" sit on these two positions only on a JIS layout.
    let vk = |scan| unsafe { MapVirtualKeyW(scan, MAPVK_VSC_TO_VK_EX) };
    (vk(0x1B), vk(0x2B)) == (0xDB, 0xDD)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn is_jis_keyboard() -> bool {
    false
}

pub fn is_known(key: &str) -> bool {
    mac_code(key).is_some()
}

/// The modifier a modifier key stands for (a held ⇧ also sets the shift flag).
pub fn modifier_of(key: &str) -> Option<Modifier> {
    match key {
        "ShiftLeft" => Some(Modifier::Shift),
        "ControlLeft" => Some(Modifier::Ctrl),
        "AltLeft" => Some(Modifier::Alt),
        "MetaLeft" => Some(Modifier::Cmd),
        _ => None,
    }
}

#[cfg(test)]
pub fn all_keys() -> impl Iterator<Item = &'static str> {
    MAC_CODES.iter().map(|(k, _)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_and_codes_are_unique() {
        let names: HashSet<_> = all_keys().collect();
        assert_eq!(names.len(), MAC_CODES.len());
        let codes: HashSet<_> = MAC_CODES.iter().map(|(_, c)| c).collect();
        assert_eq!(codes.len(), MAC_CODES.len());
    }

    #[test]
    fn win_codes_cover_all_keys_except_explicit_unsupported() {
        let mac_names: HashSet<&str> = all_keys().collect();
        let win_names: HashSet<&str> = WIN_CODES.iter().map(|(k, _)| *k).collect();
        let unsupported: HashSet<&str> = WIN_UNSUPPORTED.iter().copied().collect();

        // No duplicate names in WIN_CODES, and no overlap with WIN_UNSUPPORTED.
        assert_eq!(win_names.len(), WIN_CODES.len());
        assert!(win_names.is_disjoint(&unsupported));

        // WIN_CODES union WIN_UNSUPPORTED equals MAC_CODES.
        let covered: HashSet<&str> = win_names.union(&unsupported).copied().collect();
        assert_eq!(covered, mac_names);
    }

    #[test]
    fn numpad_codes_are_told_from_the_main_keys() {
        let numpad = |key| is_numpad_mac_code(mac_code(key).unwrap());
        assert!(numpad("NumpadAdd") && numpad("NumpadSubtract") && numpad("Numpad0"));
        assert!(!numpad("Minus") && !numpad("Digit0") && !numpad("ArrowUp") && !numpad("NumLock"));
    }

    #[test]
    fn lookups() {
        assert_eq!(mac_code("KeyZ"), Some(0x06));
        assert_eq!(mac_code("Nope"), None);
        assert_eq!(win_code("KeyZ"), Some(WinKey::std(0x5A)));
        assert_eq!(win_code("MetaLeft"), Some(WinKey::ext(0x5B)));
        assert_eq!(win_code("Lang1"), Some(WinKey::std(0x16)));
        assert_eq!(win_code("Lang2"), Some(WinKey::std(0x1A)));
        assert_eq!(win_code("NumpadEqual"), None);
        assert_eq!(
            win_from_mac_code(mac_code("NumpadEqual").unwrap()),
            Err("このOSでは送信できないキーです: NumpadEqual".into())
        );
        assert_eq!(modifier_of("AltLeft"), Some(Modifier::Alt));
    }

    #[test]
    fn resolve_win_key_preserves_us_and_maps_jis_physical_symbols() {
        // US 104-key scan code -> VK table (MAPVK_VSC_TO_VK_EX).
        let us_map = |sc: u32| -> u32 {
            match sc {
                0x0C => 0xBD, // Minus -> VK_OEM_MINUS
                0x0D => 0xBB, // Equal -> VK_OEM_PLUS
                0x1A => 0xDB, // BracketLeft -> VK_OEM_4
                0x1B => 0xDD, // BracketRight -> VK_OEM_6
                0x2B => 0xDC, // Backslash -> VK_OEM_5
                0x27 => 0xBA, // Semicolon -> VK_OEM_1
                0x28 => 0xDE, // Quote -> VK_OEM_7
                0x29 => 0xC0, // Backquote -> VK_OEM_3
                0x33 => 0xBC, // Comma -> VK_OEM_COMMA
                0x34 => 0xBE, // Period -> VK_OEM_PERIOD
                0x35 => 0xBF, // Slash -> VK_OEM_2
                _ => 0,
            }
        };
        // On a US layout, every symbol key resolves to the exact same VK as before.
        for &(name, expected_vk) in &[
            ("Minus", 0xBD),
            ("Equal", 0xBB),
            ("BracketLeft", 0xDB),
            ("BracketRight", 0xDD),
            ("Backslash", 0xDC),
            ("Semicolon", 0xBA),
            ("Quote", 0xDE),
            ("Backquote", 0xC0),
            ("Comma", 0xBC),
            ("Period", 0xBE),
            ("Slash", 0xBF),
            ("IntlYen", 0xDC),
            ("IntlRo", 0xE2),
        ] {
            let wk = win_code(name).unwrap();
            let (vk, sc) = resolve_win_key(wk, us_map, |_| 0, |_| 0);
            assert_eq!(vk, expected_vk, "US layout mismatch for {name}");
            assert_eq!(Some(sc), wk.scan);
        }

        // Japanese 106/109 (JIS) scan code -> VK table (MAPVK_VSC_TO_VK_EX).
        let jis_map = |sc: u32| -> u32 {
            match sc {
                0x0C => 0xBD, // - -> VK_OEM_MINUS
                0x0D => 0xDE, // ^ -> VK_OEM_7
                0x1A => 0xC0, // @ -> VK_OEM_3
                0x1B => 0xDB, // [ -> VK_OEM_4
                0x2B => 0xDD, // ] -> VK_OEM_6
                0x27 => 0xBB, // ; -> VK_OEM_PLUS
                0x28 => 0xBA, // : -> VK_OEM_1
                0x29 => 0xF3, // Hankaku/Zenkaku -> VK_OEM_AUTO
                0x7D => 0xDC, // ¥ -> VK_OEM_5
                0x73 => 0xE2, // \ _ -> VK_OEM_102
                _ => 0,
            }
        };
        assert_eq!(
            resolve_win_key(win_code("BracketRight").unwrap(), jis_map, |_| 0, |_| 0),
            (0xDB, 0x1B)
        );
        assert_eq!(
            resolve_win_key(win_code("Backslash").unwrap(), jis_map, |_| 0, |_| 0),
            (0xDD, 0x2B)
        );
        assert_eq!(
            resolve_win_key(win_code("IntlYen").unwrap(), jis_map, |_| 0, |_| 0),
            (0xDC, 0x7D)
        );
        assert_eq!(
            resolve_win_key(win_code("Equal").unwrap(), jis_map, |_| 0, |_| 0),
            (0xDE, 0x0D)
        );

        // When MapVirtualKeyExW returns 0, falls back to the stored VK while keeping the scan code.
        assert_eq!(
            resolve_win_key(win_code("BracketRight").unwrap(), |_| 0, |_| 0, |_| 0),
            (0xDD, 0x1B)
        );
        // Non-scan keys still use map_vk_to_vsc.
        assert_eq!(
            resolve_win_key(win_code("KeyA").unwrap(), |_| 0, |_| 0x1E, |_| 0),
            (0x41, 0x1E)
        );
    }

    #[test]
    fn resolve_win_key_handles_intlro_across_101_jis_and_abnt() {
        let intl_ro = win_code("IntlRo").unwrap();
        // 101/102 layout: scan 0x73 maps to VK_ABNT_C1 (0xC1) with no char -> fall back to VK_OEM_102 (0xE2).
        assert_eq!(
            resolve_win_key(
                intl_ro,
                |sc| if sc == 0x73 { 0xC1 } else { 0 },
                |_| 0,
                |_| 0,
            ),
            (0xE2, 0x73)
        );
        // JIS 106/109 layout: scan 0x73 maps directly to VK_OEM_102 (0xE2).
        assert_eq!(
            resolve_win_key(
                intl_ro,
                |sc| if sc == 0x73 { 0xE2 } else { 0 },
                |_| 0,
                |_| 0,
            ),
            (0xE2, 0x73)
        );
        // Brazilian ABNT layout: scan 0x73 maps to VK_ABNT_C1 (0xC1) and produces '/' -> preserve 0xC1.
        assert_eq!(
            resolve_win_key(
                intl_ro,
                |sc| if sc == 0x73 { 0xC1 } else { 0 },
                |_| 0,
                |vk| if vk == 0xC1 { '/' as u32 } else { 0 },
            ),
            (0xC1, 0x73)
        );
        // Dead-key high bit (non-zero) also counts as mapped and preserves 0xC1.
        assert_eq!(
            resolve_win_key(
                intl_ro,
                |sc| if sc == 0x73 { 0xC1 } else { 0 },
                |_| 0,
                |vk| if vk == 0xC1 { 0x8000_002F } else { 0 },
            ),
            (0xC1, 0x73)
        );
    }
}
