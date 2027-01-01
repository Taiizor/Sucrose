//! The keys of macOS as values: the modifiers of an event's flags and the [`KeyStroke`] of one event of the keyboard
//! (06-CONTEXT D-11). Nothing here touches the OS, so it is built and tested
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

    #[test]
    fn the_flags_of_an_event_say_which_modifiers_are_held() {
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
            (shift.code, shift.character, shift.unmodified, shift.modifiers.shift),
            (56, 0, 0, true)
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
            assert_eq!(stroke.kind, StrokeKind::Down);
        }
        let one = stroke(Heard::Down, 0, 0, "ab", "a").expect("a stroke");
        assert_eq!((one.character, one.unmodified), (0, u16::from(b'a')));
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
        }
    }
}
