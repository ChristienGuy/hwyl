//! Physical keys Hyper chords can use: Carbon virtual key codes, their
//! config names (US-style), and keycap legends.
//!
//! [`KEYS`] lists every bindable key: anything but modifiers, Caps Lock and
//! F18 (Caps Lock is remapped to it). Character keys print what the active
//! keyboard layout puts on them ([`KeyCode::legend`]), falling back to the
//! US legend.

use std::ffi::c_void;

/// A physical key: a Carbon `kVK_*` virtual key code (layout independent).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyCode(pub u16);

impl KeyCode {
    pub const LEFT: KeyCode = KeyCode(0x7B);
    pub const RIGHT: KeyCode = KeyCode(0x7C);
    pub const DOWN: KeyCode = KeyCode(0x7D);
    pub const UP: KeyCode = KeyCode(0x7E);
    pub const SPACE: KeyCode = KeyCode(0x31);
    pub const LEFT_BRACKET: KeyCode = KeyCode(0x21);
    pub const RIGHT_BRACKET: KeyCode = KeyCode(0x1E);

    /// The [`KEYS`] entry, if this key can be bound.
    pub fn info(self) -> Option<&'static KeyInfo> {
        KEYS.iter().find(|k| k.code == self)
    }

    /// Canonical config name (`"t"`, `"f5"`, `"["`, `"left"`).
    pub fn name(self) -> Option<&'static str> {
        self.info().map(|k| k.name)
    }

    /// Looks up a config name or alias, ignoring ASCII case.
    pub fn from_name(name: &str) -> Option<KeyCode> {
        let name = name.to_ascii_lowercase();
        KEYS.iter()
            .find(|k| k.name == name || k.aliases.contains(&name.as_str()))
            .map(|k| k.code)
    }

    /// What the keycap shows. Character keys ask the active keyboard layout,
    /// so call on the main thread (Text Input Sources require it).
    pub fn legend(self) -> Option<Legend> {
        let us = self.info()?.legend;
        Some(match us {
            Legend::Char(_) => layout_char(self).map_or(us, Legend::Char),
            _ => us,
        })
    }
}

/// A keycap legend. `kit::Key::{char, function, new}` draw each kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Legend {
    /// Prints a character (letters, digits, punctuation): layout dependent.
    Char(char),
    /// `F1`…`F20`.
    Function(u8),
    /// A non-printing key: one-glyph legend and full name.
    Named {
        glyph: &'static str,
        name: &'static str,
    },
}

/// One bindable key.
#[derive(Debug)]
pub struct KeyInfo {
    pub code: KeyCode,
    /// Canonical config name, written back to the config file.
    pub name: &'static str,
    /// Other accepted config names.
    pub aliases: &'static [&'static str],
    /// The US-layout legend.
    pub legend: Legend,
}

const fn ch(code: u16, name: &'static str, c: char) -> KeyInfo {
    KeyInfo {
        code: KeyCode(code),
        name,
        aliases: &[],
        legend: Legend::Char(c),
    }
}

const fn ch_aka(
    code: u16,
    name: &'static str,
    aliases: &'static [&'static str],
    c: char,
) -> KeyInfo {
    KeyInfo {
        code: KeyCode(code),
        name,
        aliases,
        legend: Legend::Char(c),
    }
}

const fn named(
    code: u16,
    name: &'static str,
    aliases: &'static [&'static str],
    glyph: &'static str,
    full: &'static str,
) -> KeyInfo {
    KeyInfo {
        code: KeyCode(code),
        name,
        aliases,
        legend: Legend::Named { glyph, name: full },
    }
}

const fn f(code: u16, name: &'static str, n: u8) -> KeyInfo {
    KeyInfo {
        code: KeyCode(code),
        name,
        aliases: &[],
        legend: Legend::Function(n),
    }
}

/// Every bindable key, in keyboard order (Carbon `kVK_*` codes).
pub const KEYS: &[KeyInfo] = &[
    // Navigation and editing.
    named(0x7B, "left", &[], "←", "Left Arrow"),
    named(0x7C, "right", &[], "→", "Right Arrow"),
    named(0x7E, "up", &[], "↑", "Up Arrow"),
    named(0x7D, "down", &[], "↓", "Down Arrow"),
    named(0x31, "space", &[], "␣", "Space"),
    named(0x24, "return", &["enter"], "⏎", "Return"),
    named(0x30, "tab", &[], "⇥", "Tab"),
    named(0x33, "delete", &["backspace"], "⌫", "Delete"),
    named(0x75, "forward-delete", &[], "⌦", "Forward Delete"),
    named(0x35, "escape", &["esc"], "⎋", "Escape"),
    named(0x74, "page-up", &[], "⇞", "Page Up"),
    named(0x79, "page-down", &[], "⇟", "Page Down"),
    named(0x73, "home", &[], "↖", "Home"),
    named(0x77, "end", &[], "↘", "End"),
    // Number row.
    ch_aka(0x32, "`", &["backtick", "grave"], '`'),
    ch(0x12, "1", '1'),
    ch(0x13, "2", '2'),
    ch(0x14, "3", '3'),
    ch(0x15, "4", '4'),
    ch(0x17, "5", '5'),
    ch(0x16, "6", '6'),
    ch(0x1A, "7", '7'),
    ch(0x1C, "8", '8'),
    ch(0x19, "9", '9'),
    ch(0x1D, "0", '0'),
    ch_aka(0x1B, "-", &["minus"], '-'),
    ch_aka(0x18, "=", &["equals"], '='),
    // Letters and punctuation.
    ch(0x0C, "q", 'q'),
    ch(0x0D, "w", 'w'),
    ch(0x0E, "e", 'e'),
    ch(0x0F, "r", 'r'),
    ch(0x11, "t", 't'),
    ch(0x10, "y", 'y'),
    ch(0x20, "u", 'u'),
    ch(0x22, "i", 'i'),
    ch(0x1F, "o", 'o'),
    ch(0x23, "p", 'p'),
    ch_aka(0x21, "[", &["left-bracket"], '['),
    ch_aka(0x1E, "]", &["right-bracket"], ']'),
    ch_aka(0x2A, "\\", &["backslash"], '\\'),
    ch(0x00, "a", 'a'),
    ch(0x01, "s", 's'),
    ch(0x02, "d", 'd'),
    ch(0x03, "f", 'f'),
    ch(0x05, "g", 'g'),
    ch(0x04, "h", 'h'),
    ch(0x26, "j", 'j'),
    ch(0x28, "k", 'k'),
    ch(0x25, "l", 'l'),
    ch_aka(0x29, ";", &["semicolon"], ';'),
    ch_aka(0x27, "'", &["quote"], '\''),
    ch(0x06, "z", 'z'),
    ch(0x07, "x", 'x'),
    ch(0x08, "c", 'c'),
    ch(0x09, "v", 'v'),
    ch(0x0B, "b", 'b'),
    ch(0x2D, "n", 'n'),
    ch(0x2E, "m", 'm'),
    ch_aka(0x2B, ",", &["comma"], ','),
    ch_aka(0x2F, ".", &["period"], '.'),
    ch_aka(0x2C, "/", &["slash"], '/'),
    // ISO keyboards' extra key, left of 1 (or of Z).
    ch_aka(0x0A, "§", &["section"], '§'),
    // Function keys; F18 is Caps Lock.
    f(0x7A, "f1", 1),
    f(0x78, "f2", 2),
    f(0x63, "f3", 3),
    f(0x76, "f4", 4),
    f(0x60, "f5", 5),
    f(0x61, "f6", 6),
    f(0x62, "f7", 7),
    f(0x64, "f8", 8),
    f(0x65, "f9", 9),
    f(0x6D, "f10", 10),
    f(0x67, "f11", 11),
    f(0x6F, "f12", 12),
    f(0x69, "f13", 13),
    f(0x6B, "f14", 14),
    f(0x71, "f15", 15),
    f(0x6A, "f16", 16),
    f(0x40, "f17", 17),
    f(0x50, "f19", 19),
    f(0x5A, "f20", 20),
    // Keypad.
    named(0x52, "keypad-0", &[], "0", "Keypad 0"),
    named(0x53, "keypad-1", &[], "1", "Keypad 1"),
    named(0x54, "keypad-2", &[], "2", "Keypad 2"),
    named(0x55, "keypad-3", &[], "3", "Keypad 3"),
    named(0x56, "keypad-4", &[], "4", "Keypad 4"),
    named(0x57, "keypad-5", &[], "5", "Keypad 5"),
    named(0x58, "keypad-6", &[], "6", "Keypad 6"),
    named(0x59, "keypad-7", &[], "7", "Keypad 7"),
    named(0x5B, "keypad-8", &[], "8", "Keypad 8"),
    named(0x5C, "keypad-9", &[], "9", "Keypad 9"),
    named(0x41, "keypad-.", &["keypad-period"], ".", "Keypad Period"),
    named(
        0x43,
        "keypad-*",
        &["keypad-multiply"],
        "*",
        "Keypad Multiply",
    ),
    named(0x45, "keypad-+", &["keypad-plus"], "+", "Keypad Plus"),
    named(0x4E, "keypad--", &["keypad-minus"], "-", "Keypad Minus"),
    named(0x4B, "keypad-/", &["keypad-divide"], "/", "Keypad Divide"),
    named(0x51, "keypad-=", &["keypad-equals"], "=", "Keypad Equals"),
    named(0x4C, "keypad-enter", &[], "⌤", "Keypad Enter"),
    named(0x47, "keypad-clear", &[], "⌧", "Keypad Clear"),
];

/// The character the active keyboard layout prints on `code` (unshifted),
/// or `None` if it prints nothing visible.
fn layout_char(code: KeyCode) -> Option<char> {
    // SAFETY: TIS/UCKeyTranslate per their headers. The layout data belongs
    // to `source`, which is released only after the last use of `layout`.
    unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let mut out = None;
        if !data.is_null() {
            let layout = CFDataGetBytePtr(data);
            let mut dead = 0u32;
            let mut buf = [0u16; 4];
            let mut len = 0usize;
            let status = UCKeyTranslate(
                layout.cast(),
                code.0,
                K_UC_KEY_ACTION_DISPLAY,
                0,
                LMGetKbdType() as u32,
                K_UC_KEY_TRANSLATE_NO_DEAD_KEYS,
                &mut dead,
                buf.len(),
                &mut len,
                buf.as_mut_ptr(),
            );
            if status == 0 {
                out = visible_char(&buf[..len.min(buf.len())]);
            }
        }
        CFRelease(source);
        out
    }
}

/// The single visible character in `utf16`, if that's what it holds.
fn visible_char(utf16: &[u16]) -> Option<char> {
    let mut chars = char::decode_utf16(utf16.iter().copied());
    let c = chars.next()?.ok()?;
    (chars.next().is_none() && !c.is_control() && !c.is_whitespace()).then_some(c)
}

const K_UC_KEY_ACTION_DISPLAY: u16 = 3;
const K_UC_KEY_TRANSLATE_NO_DEAD_KEYS: u32 = 1;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, key: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const c_void,
        virtual_key_code: u16,
        key_action: u16,
        modifier_key_state: u32,
        keyboard_type: u32,
        key_translate_options: u32,
        dead_key_state: *mut u32,
        max_string_length: usize,
        actual_string_length: *mut usize,
        unicode_string: *mut u16,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFRelease(cf: *const c_void);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn codes_and_names_are_unique() {
        let mut codes = HashSet::new();
        let mut names = HashSet::new();
        for k in KEYS {
            assert!(codes.insert(k.code), "duplicate code {:?}", k.code);
            assert!(names.insert(k.name), "duplicate name {}", k.name);
            for a in k.aliases {
                assert!(names.insert(a), "duplicate alias {a}");
            }
        }
    }

    #[test]
    fn names_are_lower_case() {
        for k in KEYS {
            assert_eq!(k.name, k.name.to_ascii_lowercase());
            for a in k.aliases {
                assert_eq!(*a, a.to_ascii_lowercase());
            }
        }
    }

    #[test]
    fn modifiers_caps_lock_and_f18_are_not_bindable() {
        // Command, Shift, Caps Lock, Option, Control, right-hand ones, Fn, F18.
        for code in [0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x4F] {
            assert_eq!(KeyCode(code).info().map(|k| k.name), None, "{code:#x}");
        }
        assert_eq!(KeyCode::from_name("f18"), None);
        assert_eq!(KeyCode::from_name("caps-lock"), None);
    }

    #[test]
    fn names_round_trip() {
        for k in KEYS {
            assert_eq!(KeyCode::from_name(k.name), Some(k.code));
            assert_eq!(k.code.name(), Some(k.name));
            for a in k.aliases {
                assert_eq!(KeyCode::from_name(a), Some(k.code));
            }
        }
    }

    #[test]
    fn carbon_codes() {
        let code = |n| KeyCode::from_name(n).unwrap().0;
        assert_eq!(code("a"), 0x00);
        assert_eq!(code("t"), 0x11);
        assert_eq!(code("f5"), 0x60);
        assert_eq!(code("["), 0x21);
        assert_eq!(code("left-bracket"), 0x21);
        assert_eq!(code("]"), 0x1E);
        assert_eq!(code("space"), 0x31);
        assert_eq!(code("left"), 0x7B);
        assert_eq!(code("right"), 0x7C);
        assert_eq!(code("down"), 0x7D);
        assert_eq!(code("up"), 0x7E);
        assert_eq!(code("T"), 0x11);
        assert_eq!(code("F12"), 0x6F);
        assert_eq!(KeyCode::from_name("nope"), None);
    }

    #[test]
    fn named_glyphs_are_one_char() {
        for k in KEYS {
            if let Legend::Named { glyph, .. } = k.legend {
                assert_eq!(glyph.chars().count(), 1, "{}", k.name);
            }
        }
    }

    #[test]
    fn visible_char_filters() {
        let utf16 = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(visible_char(&utf16("t")), Some('t'));
        assert_eq!(visible_char(&utf16("§")), Some('§'));
        assert_eq!(visible_char(&utf16("")), None);
        assert_eq!(visible_char(&utf16("ab")), None);
        assert_eq!(visible_char(&utf16(" ")), None);
        assert_eq!(visible_char(&[0x10]), None);
    }
}
