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

/// The Windows virtual-key code of the Mac key code `code`.
pub(crate) fn windows_vk(_code: u16) -> u16 {
    0
}

/// The modifiers the event flags `flags` say are held.
pub(crate) fn modifiers_of(_flags: u64) -> KeyModifiers {
    KeyModifiers::default()
}

/// The stroke of one event of the keyboard.
pub(crate) fn stroke(_heard: Heard, code: u16, _flags: u64, _characters: &str, _unmodified: &str) -> Option<KeyStroke> {
    Some(KeyStroke {
        code,
        vk: 0,
        character: 0,
        unmodified: 0,
        modifiers: KeyModifiers::default(),
        kind: StrokeKind::Down,
    })
}

/// [`stroke`] for one event after another.
#[derive(Debug, Default)]
pub(crate) struct KeyReader;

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
        stroke(heard, code, flags, characters, unmodified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: u64 = 1 << 16;
    const SHIFT: u64 = 1 << 17;
    const CONTROL: u64 = 1 << 18;
    const OPTION: u64 = 1 << 19;
    const COMMAND: u64 = 1 << 20;
    const NUMERIC_PAD: u64 = 1 << 21;
    const FUNCTION: u64 = 1 << 23;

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
