//! The lights of the buttons of the FM-1. The device only shows what it was last told: which are lit
//! for a key that is held is decided here. It tells of every key, so nothing but bits is kept.

use serde::{Deserialize, Deserializer, Serialize};

pub(super) const CMD: u8 = 0x18;
/// One byte for every row of lights: the low four bits are its columns lit weakly, and the same
/// column in the high four as well makes it bright. The high ones alone are not used.
pub(super) type Rows = [u8; 11];
pub(super) const OFF: Rows = [0; 11];
const WEAK: u8 = 0x01;
const BRIGHT: u8 = 0x11;
const ALL_WEAK: Rows = [0x0F; 11];

const FIRST_NOTE: u8 = 39;
/// Row and column of the light of every key: 14 buttons, then 27 keys of the keyboard.
/// The knobs, which have none, send other notes.
#[rustfmt::skip]
const PLACES: [(u8, u8); 41] = [
    (0, 1), (1, 1), (6, 2), (4, 2), (2, 2), (0, 2), (9, 3), (8, 3), (7, 2), (5, 2), (3, 2), (1, 2), (10, 3), (7, 3),
    (3, 1), (2, 1), (5, 1), (4, 1), (7, 1), (6, 1), (8, 1), (9, 1), (10, 1),
    (0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0),
    (0, 3), (1, 3), (2, 3), (3, 3), (4, 3), (6, 3), (5, 3),
];

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    #[default]
    Off,
    /// Only while held.
    Weak,
    Bright,
    /// All of them weakly, and bright while held.
    Always,
}

impl Mode {
    /// Off for anything unknown: another version may have written it, and the pictures in the same
    /// file must not be lost for it.
    pub(crate) fn read<'de, D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(from)?;
        Ok(serde_json::from_value(value).unwrap_or_default())
    }
}

/// The keys that are held, one bit for each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Held(u64);

impl Held {
    /// Whether it changed anything.
    pub(super) fn set(&mut self, note: u8, down: bool) -> bool {
        let Some(key) = note
            .checked_sub(FIRST_NOTE)
            .filter(|key| usize::from(*key) < PLACES.len())
        else {
            return false;
        };
        let before = self.0;
        if down {
            self.0 |= 1 << key;
        } else {
            self.0 &= !(1 << key);
        }
        self.0 != before
    }
}

pub(super) fn rows(mode: Mode, held: Held) -> Rows {
    let (mut rows, lit) = match mode {
        Mode::Off => return OFF,
        Mode::Weak => (OFF, WEAK),
        Mode::Bright => (OFF, BRIGHT),
        Mode::Always => (ALL_WEAK, BRIGHT),
    };
    for (key, (row, column)) in PLACES.iter().enumerate() {
        if held.0 >> key & 1 == 1 {
            rows[usize::from(*row)] |= lit << column;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn held(notes: &[u8]) -> Held {
        let mut held = Held::default();
        for note in notes {
            assert!(held.set(*note, true));
        }
        held
    }

    #[test]
    fn every_key_has_a_light_of_its_own() {
        let places: std::collections::HashSet<_> = PLACES.iter().collect();
        assert_eq!(places.len(), PLACES.len());
        assert!(PLACES.iter().all(|(row, column)| *row < 11 && *column < 4));
    }

    #[test]
    fn a_held_key_is_lit_as_chosen() {
        // HOME: row 7, column 2.
        let home = held(&[47]);
        assert_eq!(rows(Mode::Off, home), OFF);
        assert_eq!(rows(Mode::Weak, home)[7], 0x04);
        assert_eq!(rows(Mode::Bright, home)[7], 0x44);
        assert_eq!(rows(Mode::Always, home)[7], 0x4F);
        assert_eq!(rows(Mode::Always, Held::default()), ALL_WEAK);
        // HOME and REC are in the same row.
        assert_eq!(rows(Mode::Bright, held(&[47, 52]))[7], 0xCC);
    }

    #[test]
    fn keys_go_out_one_by_one_and_knobs_do_nothing() {
        let mut keys = held(&[39, 79]);
        assert!(!keys.set(39, true));
        assert!(keys.set(39, false));
        assert_eq!(keys, held(&[79]));
        for note in [0, 38, 80, 87, 101, 127] {
            assert!(!keys.set(note, true));
        }
    }

    #[test]
    fn anything_unknown_is_off() {
        assert_eq!(Mode::read(json!("always")).unwrap(), Mode::Always);
        for value in [json!(null), json!(3), json!("x")] {
            assert_eq!(Mode::read(value).unwrap(), Mode::Off);
        }
    }
}
