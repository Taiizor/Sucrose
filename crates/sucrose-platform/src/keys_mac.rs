//! The keys of macOS as values: the Windows virtual-key code of a key code, the modifiers of an event's flags and the
//! [`KeyStroke`] of one event of the keyboard (06-CONTEXT D-11). Nothing here touches the OS, so it is built and tested
//! on every one; the event tap that hears the keys is `os_macos/input.rs`. Nothing typed is kept or logged here (T-04-45).

use crate::input::{KeyModifiers, KeyStroke, StrokeKind};

/// The kind of event the tap heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Heard {
    /// A key went down.
    Down,
    /// A key came up.
    Up,
    /// The flags of the modifiers changed.
    Flags,
}

/// The flags of an event of macOS that say a modifier is held (`kCGEventFlagMask…`, which NSEvent's flags are too).
const CAPS_LOCK: u64 = 1 << 16;
const SHIFT: u64 = 1 << 17;
const CONTROL: u64 = 1 << 18;
const OPTION: u64 = 1 << 19;
const COMMAND: u64 = 1 << 20;
const NUMERIC_PAD: u64 = 1 << 21;
const FUNCTION: u64 = 1 << 23;

/// The Windows virtual-key code of each Mac key code below 128, 0 where it has none: Chromium's table
/// `KeyboardCodeFromKeyCode` (`ui/events/keycodes/keyboard_code_conversion_mac.mm`). It says where a key lies, not what
/// the keyboard layout puts there.
#[rustfmt::skip]
const VIRTUAL_KEYS: [u8; 128] = [
    // 0x00: A S D F H G Z X C V, the ISO key, B Q W E R
    0x41, 0x53, 0x44, 0x46, 0x48, 0x47, 0x5A, 0x58, 0x43, 0x56, 0xC0, 0x42, 0x51, 0x57, 0x45, 0x52,
    // 0x10: Y T 1 2 3 4 6 5 = 9 7 - 8 0 ] O
    0x59, 0x54, 0x31, 0x32, 0x33, 0x34, 0x36, 0x35, 0xBB, 0x39, 0x37, 0xBD, 0x38, 0x30, 0xDD, 0x4F,
    // 0x20: U [ I P Return L J ' K ; \ , / N M .
    0x55, 0xDB, 0x49, 0x50, 0x0D, 0x4C, 0x4A, 0xDE, 0x4B, 0xBA, 0xDC, 0xBC, 0xBF, 0x4E, 0x4D, 0xBE,
    // 0x30: Tab Space ` Delete, -, Escape, right and left Command, Shift, Caps Lock, Option, Control, right Shift,
    // Option and Control, Fn
    0x09, 0x20, 0xC0, 0x08, 0x00, 0x1B, 0x5D, 0x5B, 0x10, 0x14, 0x12, 0x11, 0x10, 0x12, 0x11, 0x00,
    // 0x40: F17, keypad . * + Clear, volume up, down and mute, keypad / Enter -, F18
    0x80, 0x6E, 0x00, 0x6A, 0x00, 0x6B, 0x00, 0x0C, 0xAF, 0xAE, 0xAD, 0x6F, 0x0D, 0x00, 0x6D, 0x81,
    // 0x50: F19, keypad = 0 to 7, F20, keypad 8 and 9, the three keys of a Japanese keyboard
    0x82, 0xBB, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x83, 0x68, 0x69, 0x00, 0x00, 0x00,
    // 0x60: F5 F6 F7 F3 F8 F9, Eisu, F11, Kana, F13 F16 F14, F10, the menu key, F12
    0x74, 0x75, 0x76, 0x72, 0x77, 0x78, 0x00, 0x7A, 0x00, 0x7C, 0x7F, 0x7D, 0x00, 0x79, 0x5D, 0x7B,
    // 0x70: F15, Help, Home, Page Up, Forward Delete, F4, End, F2, Page Down, F1, left, right, down, up
    0x00, 0x7E, 0x2D, 0x24, 0x21, 0x2E, 0x73, 0x23, 0x71, 0x22, 0x70, 0x25, 0x27, 0x28, 0x26, 0x00,
];

/// The Windows virtual-key code of the Mac key code `code`.
pub(crate) fn windows_vk(code: u16) -> u16 {
    VIRTUAL_KEYS.get(usize::from(code)).copied().map_or(0, u16::from)
}

/// The modifiers the event flags `flags` say are held.
pub(crate) fn modifiers_of(flags: u64) -> KeyModifiers {
    let held = |flag| flags & flag != 0;
    KeyModifiers {
        shift: held(SHIFT),
        control: held(CONTROL),
        option: held(OPTION),
        command: held(COMMAND),
        caps_lock: held(CAPS_LOCK),
        numeric_pad: held(NUMERIC_PAD),
        function: held(FUNCTION),
    }
}

/// The flag of the modifier key `code`, the bit of the flags that a real keyboard sets for this key alone
/// (`NX_DEVICE…KEYMASK` of `IOLLEvent.h`) and that of its twin on the other side; `None` for any other key.
fn modifier_of(code: u16) -> Option<(u64, u64, u64)> {
    Some(match code {
        // Right and left Command.
        54 => (COMMAND, 0x10, 0x08),
        55 => (COMMAND, 0x08, 0x10),
        // Left Shift, Caps Lock, left Option, left Control.
        56 => (SHIFT, 0x02, 0x04),
        57 => (CAPS_LOCK, 0, 0),
        58 => (OPTION, 0x20, 0x40),
        59 => (CONTROL, 0x01, 0x2000),
        // Right Shift, right Option, right Control.
        60 => (SHIFT, 0x04, 0x02),
        61 => (OPTION, 0x40, 0x20),
        62 => (CONTROL, 0x2000, 0x01),
        _ => return None,
    })
}

/// The one UTF-16 unit of `text`, 0 when it has none or more than one.
fn one_unit(text: &str) -> u16 {
    let mut units = text.encode_utf16();
    match (units.next(), units.next()) {
        (Some(unit), None) => unit,
        _ => 0,
    }
}

/// The stroke of one event of the keyboard: `code` and `flags` as the event says them, `characters` and `unmodified` as
/// NSEvent says them for a key that went down or up, both empty for the flags. `None` for what no page hears: a dead key,
/// which types nothing by itself (D-65 (9)), and a change of the flags that is no modifier key's (Fn).
pub(crate) fn stroke(heard: Heard, code: u16, flags: u64, characters: &str, unmodified: &str) -> Option<KeyStroke> {
    let (kind, flags, character, unmodified) = match heard {
        Heard::Flags => {
            let (flag, own, twin) = modifier_of(code)?;
            let either = flags & flag != 0;
            let mine = flags & own != 0;
            // Where the side's own bit agrees with the flag it decides, else the flag (a posted event has no such bit).
            // Chromium reads a release this way (`ui/events/cocoa/cocoa_event_utils.mm`).
            let down = if either == (mine || flags & twin != 0) {
                mine
            } else {
                either
            };
            // The engines tell a release from a press by the flag, so a released key's flag is not held.
            let flags = if down { flags } else { flags & !flag };
            (StrokeKind::Modifier { down }, flags, 0, 0)
        }
        Heard::Down | Heard::Up => {
            if characters.is_empty() {
                return None;
            }
            let kind = if heard == Heard::Down {
                StrokeKind::Down
            } else {
                StrokeKind::Up
            };
            (kind, flags, one_unit(characters), one_unit(unmodified))
        }
    };
    Some(KeyStroke {
        code,
        vk: windows_vk(code),
        character,
        unmodified,
        modifiers: modifiers_of(flags),
        kind,
    })
}

/// [`stroke`] for one event after another: the release of a dead key is left out with its press, whatever macOS says it
/// types then.
#[derive(Debug, Default)]
pub(crate) struct KeyReader {
    /// A bit for each key code below 128 whose press was a dead key and whose release has not come.
    dead: u128,
}

impl KeyReader {
    /// The stroke of the next event.
    pub(crate) fn read(
        &mut self,
        heard: Heard,
        code: u16,
        flags: u64,
        characters: &str,
        unmodified: &str,
    ) -> Option<KeyStroke> {
        let bit = 1_u128.checked_shl(u32::from(code)).unwrap_or(0);
        let stroke = stroke(heard, code, flags, characters, unmodified);
        match heard {
            Heard::Down if stroke.is_none() => self.dead |= bit,
            Heard::Down => self.dead &= !bit,
            Heard::Up if self.dead & bit != 0 => {
                self.dead &= !bit;
                return None;
            }
            Heard::Up | Heard::Flags => {}
        }
        stroke
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: u64 = CAPS_LOCK;

    /// The key codes of `kVK_…` (HIToolbox `Events.h`) beside the Windows codes of Chromium's table.
    #[test]
    fn the_keys_of_an_apple_keyboard_have_their_windows_codes() {
        let letters: [u16; 26] = [
            0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6,
        ];
        for (code, letter) in letters.into_iter().zip(b'A'..=b'Z') {
            assert_eq!(windows_vk(code), u16::from(letter), "the letter {}", char::from(letter));
        }
        let digits: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
        for (code, digit) in digits.into_iter().zip(b'0'..=b'9') {
            assert_eq!(windows_vk(code), u16::from(digit), "the digit {}", char::from(digit));
        }
        // F1 to F20.
        let row: [u16; 20] = [
            122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
        ];
        for (code, vk) in row.into_iter().zip(0x70..) {
            assert_eq!(windows_vk(code), vk, "F{}", vk - 0x6F);
        }
        let named: [(u16, u16, &str); 28] = [
            (123, 0x25, "left"),
            (126, 0x26, "up"),
            (124, 0x27, "right"),
            (125, 0x28, "down"),
            (115, 0x24, "Home"),
            (119, 0x23, "End"),
            (116, 0x21, "Page Up"),
            (121, 0x22, "Page Down"),
            (56, 0x10, "left Shift"),
            (60, 0x10, "right Shift"),
            (59, 0x11, "left Control"),
            (62, 0x11, "right Control"),
            (58, 0x12, "left Option"),
            (61, 0x12, "right Option"),
            (55, 0x5B, "left Command"),
            (54, 0x5D, "right Command"),
            (57, 0x14, "Caps Lock"),
            (36, 0x0D, "Return"),
            (48, 0x09, "Tab"),
            (49, 0x20, "Space"),
            (51, 0x08, "Delete"),
            (117, 0x2E, "Forward Delete"),
            (53, 0x1B, "Escape"),
            (82, 0x60, "keypad 0"),
            (92, 0x69, "keypad 9"),
            (65, 0x6E, "keypad decimal"),
            (76, 0x0D, "keypad Enter"),
            (10, 0xC0, "the ISO key"),
        ];
        for (code, vk, name) in named {
            assert_eq!(windows_vk(code), vk, "{name}");
        }
        for (code, vk) in (83..=89).zip(0x61..) {
            assert_eq!(windows_vk(code), vk, "keypad {}", vk - 0x60);
        }
        assert_eq!(windows_vk(91), 0x68, "keypad 8");
        // Fn, a code with no key, and codes past the table.
        for unknown in [63, 52, 127, 128, u16::MAX] {
            assert_eq!(windows_vk(unknown), 0, "{unknown}");
        }
        assert_eq!(
            modifiers_of(CAPS | SHIFT | CONTROL | OPTION | COMMAND | NUMERIC_PAD | FUNCTION | 0x100),
            KeyModifiers {
                shift: true,
                control: true,
                option: true,
                command: true,
                caps_lock: true,
                numeric_pad: true,
                function: true,
            }
        );
        assert_eq!(modifiers_of(0x100), KeyModifiers::default());
        let held = modifiers_of(OPTION);
        assert!(held.option && !held.shift && !held.command);
    }

    #[test]
    fn a_dead_key_is_skipped_and_a_modifier_is_not() {
        // Option with E is the dead accent of the U.S. layout: it types nothing, whatever it would be without Option.
        assert_eq!(stroke(Heard::Down, 14, OPTION, "", "e"), None);
        assert_eq!(stroke(Heard::Up, 14, OPTION, "", "e"), None);
        // No characters and no modifier key.
        assert_eq!(stroke(Heard::Flags, 14, SHIFT, "", ""), None);
        assert_eq!(
            stroke(Heard::Flags, 63, FUNCTION, "", ""),
            None,
            "Fn is no key of a page"
        );
        assert_eq!(stroke(Heard::Flags, 0, 0, "", ""), None);

        let down = |code, flags| stroke(Heard::Flags, code, flags, "", "").map(|stroke| stroke.kind);
        // Each modifier, by its flag. A posted event has no more than that.
        for (code, flag) in [
            (56, SHIFT),
            (60, SHIFT),
            (59, CONTROL),
            (62, CONTROL),
            (58, OPTION),
            (61, OPTION),
            (55, COMMAND),
            (54, COMMAND),
            (57, CAPS),
        ] {
            assert_eq!(down(code, flag), Some(StrokeKind::Modifier { down: true }), "{code}");
            assert_eq!(down(code, 0), Some(StrokeKind::Modifier { down: false }), "{code}");
        }
        // A real keyboard also says which side: with both Shifts, releasing the left one leaves the flag of the right.
        let (left, right) = (0x02, 0x04);
        assert_eq!(
            down(56, SHIFT | left | right),
            Some(StrokeKind::Modifier { down: true })
        );
        assert_eq!(down(56, SHIFT | right), Some(StrokeKind::Modifier { down: false }));
        assert_eq!(down(60, SHIFT | right), Some(StrokeKind::Modifier { down: true }));
        let released = stroke(Heard::Flags, 56, SHIFT | right, "", "").expect("a stroke");
        // An engine tells a release from a press by the flag, so the released key's flag is not held.
        assert!(!released.modifiers.shift);
        let shift = stroke(Heard::Flags, 56, SHIFT, "", "").expect("a stroke");
        assert_eq!(
            (
                shift.code,
                shift.vk,
                shift.character,
                shift.unmodified,
                shift.modifiers.shift
            ),
            (56, 0x10, 0, 0, true)
        );

        // The release of a dead key is skipped with it, whatever macOS says it types then.
        let mut reader = KeyReader::default();
        assert_eq!(reader.read(Heard::Down, 14, OPTION, "", "e"), None);
        assert_eq!(reader.read(Heard::Down, 14, OPTION, "", "e"), None, "held");
        assert_eq!(reader.read(Heard::Up, 14, OPTION, "´", "e"), None);
        assert_eq!(
            reader.read(Heard::Up, 14, 0, "e", "e").map(|stroke| stroke.kind),
            Some(StrokeKind::Up),
            "one release for one skipped press"
        );
        // The letter after it arrives without its accent, press and release.
        for (heard, kind) in [(Heard::Down, StrokeKind::Down), (Heard::Up, StrokeKind::Up)] {
            let letter = reader.read(heard, 14, 0, "e", "e").expect("a stroke");
            assert_eq!((letter.kind, letter.character), (kind, u16::from(b'e')));
        }
        // A press that types clears what an unheard release left behind.
        assert_eq!(reader.read(Heard::Down, 14, OPTION, "", "e"), None);
        assert!(reader.read(Heard::Down, 14, 0, "e", "e").is_some());
        assert!(reader.read(Heard::Up, 14, 0, "e", "e").is_some());
    }

    #[test]
    fn a_key_with_more_than_one_unit_types_nothing() {
        // A key of two letters, and a character beyond the Basic Multilingual Plane.
        for text in ["ab", "\u{1F600}"] {
            let stroke = stroke(Heard::Down, 0, 0, text, text).expect("a key all the same");

            assert_eq!((stroke.character, stroke.unmodified), (0, 0));
            assert_eq!(stroke.typed(), None);
            let (character, unmodified) = stroke.engine_characters();
            assert_eq!(character, 0);
            // With neither character CEF would take the key for a modifier. A code point of AppKit's function keys
            // is one it types nothing for.
            assert!((0xF700..0xF800).contains(&unmodified), "{unmodified:#x}");
        }
        let one = stroke(Heard::Down, 0, 0, "ab", "a").expect("a stroke");
        assert_eq!((one.character, one.unmodified), (0, u16::from(b'a')));
        assert_eq!(one.engine_characters(), (0, u16::from(b'a')));
        // A modifier keeps both at 0, which is how it is told.
        let modifier = stroke(Heard::Flags, 56, SHIFT, "", "").expect("a stroke");
        assert_eq!(modifier.engine_characters(), (0, 0));
        assert_eq!(modifier.typed(), None);
    }

    #[test]
    fn arrows_and_function_keys_keep_their_code_points() {
        // The code points AppKit gives the keys without a letter (`NS…FunctionKey`).
        for (code, point) in [
            (123, '\u{F702}'),
            (126, '\u{F700}'),
            (122, '\u{F704}'),
            (117, '\u{F728}'),
        ] {
            let text = point.to_string();
            let stroke = stroke(Heard::Down, code, FUNCTION, &text, &text).expect("a stroke");

            assert_eq!(u32::from(stroke.character), u32::from(point));
            assert_eq!(u32::from(stroke.unmodified), u32::from(point));
            assert_eq!(stroke.kind, StrokeKind::Down);
            assert_eq!(stroke.typed(), None, "they type no text");
        }

        let typed = |code, flags, text: &str| stroke(Heard::Down, code, flags, text, text).and_then(|key| key.typed());
        let unit = |c: char| Some(u32::from(c) as u16);
        assert_eq!(typed(12, 0, "q"), unit('q'));
        assert_eq!(typed(18, SHIFT, "!"), unit('!'));
        assert_eq!(typed(0, OPTION, "å"), unit('å'), "Option types characters of its own");
        assert_eq!(typed(49, 0, " "), unit(' '));
        // Return and the keypad's Enter give the page a new line.
        assert_eq!(typed(36, 0, "\r"), unit('\r'));
        assert_eq!(typed(76, NUMERIC_PAD, "\u{3}"), unit('\r'));
        // Escape, Tab, Delete and a control character type nothing.
        assert_eq!(typed(53, 0, "\u{1b}"), None);
        assert_eq!(typed(48, 0, "\t"), None);
        assert_eq!(typed(51, 0, "\u{7f}"), None);
        // With Command or Control a key is a shortcut.
        assert_eq!(typed(0, COMMAND, "a"), None);
        assert_eq!(typed(0, CONTROL, "\u{1}"), None);
        assert_eq!(typed(0, CONTROL, "a"), None);
    }
}
