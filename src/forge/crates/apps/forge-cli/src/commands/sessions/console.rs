//! Key records of the Windows console as bytes for the remote terminal.
//!
//! With virtual terminal input on, the console writes what an xterm sends,
//! one record for each UTF-16 unit. Its answers to a program's questions,
//! such as "where is the cursor", come the same way and have no key code, so
//! only the unit says what was meant: a reader that goes by key codes loses
//! the Escape an answer starts with.

/// The Alt key (`VK_MENU`).
const ALT: u16 = 0x12;
/// The space bar (`VK_SPACE`) and the 2, which has the @: with Ctrl they
/// send a zero, which looks like no unit.
const ZERO: [u16; 2] = [0x20, 0x32];

/// The part of a console key record that matters here.
#[derive(Debug, Clone, Copy)]
pub(super) struct KeyRecord {
    /// Pressed, not let go.
    pub down: bool,
    /// The virtual key code; 0 when no key belongs to the unit.
    pub code: u16,
    /// The UTF-16 unit; 0 when the key types nothing.
    pub unit: u16,
    /// Whether Ctrl was held down with it.
    pub ctrl: bool,
    /// How often it counts, for a key that is held down.
    pub repeat: u16,
}

/// Puts characters together that came as two units.
#[derive(Debug, Default)]
pub(super) struct Decoder {
    first_half: Option<u16>,
}

impl Decoder {
    /// What `key` sends; empty for a key that sends nothing.
    pub(super) fn bytes(&mut self, key: KeyRecord) -> Vec<u8> {
        // Alt with digits gives its character when Alt is let go.
        let typed = key.down || (key.code == ALT && key.unit != 0);

        // Shift and the like have a code and no unit.
        let silent = key.unit == 0 && key.code != 0 && !(key.ctrl && ZERO.contains(&key.code));

        if !typed || silent {
            return Vec::new();
        }

        if (0xd800..0xdc00).contains(&key.unit) {
            self.first_half = Some(key.unit);
            return Vec::new();
        }

        let units = self.first_half.take().into_iter().chain([key.unit]);

        // Half a character cannot be sent.
        let text: String = char::decode_utf16(units).filter_map(std::result::Result::ok).collect();

        text.repeat(usize::from(key.repeat.max(1))).into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit without a key, as the console writes its answers.
    const fn unit(unit: u16) -> KeyRecord {
        KeyRecord { down: true, code: 0, unit, ctrl: false, repeat: 1 }
    }

    fn sent(keys: impl IntoIterator<Item = KeyRecord>) -> Vec<u8> {
        let mut decoder = Decoder::default();
        keys.into_iter().flat_map(|k| decoder.bytes(k)).collect()
    }

    #[test]
    fn an_answer_without_key_codes_keeps_its_escape() {
        let answer = "\x1b[3;1R\x1b[>0;10;1c";
        assert_eq!(sent(answer.encode_utf16().map(unit)), answer.as_bytes());
    }

    #[test]
    fn a_pressed_escape_is_one_escape() {
        let escape = KeyRecord { code: 0x1b, ..unit(0x1b) };
        assert_eq!(sent([escape, KeyRecord { down: false, ..escape }]), b"\x1b");
    }

    #[test]
    fn keys_that_type_nothing_send_nothing() {
        // Shift, Ctrl, Alt and Caps Lock.
        for code in [0x10, 0x11, ALT, 0x14] {
            for down in [true, false] {
                assert_eq!(sent([KeyRecord { down, code, ..unit(0) }]), b"", "{code:#x}");
            }
        }
    }

    #[test]
    fn control_keys_are_their_control_codes() {
        assert_eq!(sent([unit(3), unit(26), unit(0)]), [3, 26, 0]);

        // Ctrl, then Ctrl+Space.
        let space = KeyRecord { code: 0x20, ctrl: true, ..unit(0) };
        assert_eq!(sent([KeyRecord { code: 0x11, ..space }, space, KeyRecord { down: false, ..space }]), [0]);
    }

    #[test]
    fn characters_of_two_units_and_alt_codes_are_whole() {
        assert_eq!(sent("é ü 漢字 🙂".encode_utf16().map(unit)), "é ü 漢字 🙂".as_bytes());
        assert_eq!(sent([KeyRecord { down: false, code: ALT, ..unit(0xe9) }]), "é".as_bytes());

        // The second half never came.
        assert_eq!(sent([unit(0xd83d), unit(0x61)]), b"a");
    }

    #[test]
    fn a_key_that_is_held_down_repeats() {
        assert_eq!(sent([KeyRecord { code: 0x41, repeat: 3, ..unit(0x61) }]), b"aaa");
    }
}
