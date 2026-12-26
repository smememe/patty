//! The MASTER knob of the FM-1 picks the preset (A-07): which side it is turned to. It does
//! nothing else (owner 12-26). No device here, so it can be tested.

use crate::config::Preset;

/// What the knob sends (channel 1), and what is answered when its place is asked for.
pub const CONTROLLER: u8 = 102;

/// The side the knob is on: the top is wide so that a knob not quite
/// straight up is still there. Near a border it stays where it was.
pub fn side(before: Option<Preset>, value: u8) -> Preset {
    let (left, right) = match before {
        Some(Preset::Left) => (value < 41, value >= 95),
        Some(Preset::Top) => (value <= 32, value >= 95),
        Some(Preset::Right) => (value <= 32, value > 86),
        None => (value < 37, value > 90),
    };
    if left {
        Preset::Left
    } else if right {
        Preset::Right
    } else {
        Preset::Top
    }
}

#[derive(Default)]
pub struct Knob {
    /// `None` until its place is known.
    at: Option<Preset>,
    /// Its turn, 0 to 127, as it was last told to the page.
    told: Option<u8>,
}

impl Knob {
    pub fn side(&self) -> Option<Preset> {
        self.at
    }

    /// True when the side changed.
    pub fn set(&mut self, value: u8) -> bool {
        let before = self.at;
        self.at = Some(side(self.at, value));
        before != self.at
    }

    /// The turn to draw it with, when that is to be told: a single step can be the knob trembling.
    pub fn turned(&mut self, value: u8) -> Option<u8> {
        let still =
            |told: u8| told.abs_diff(value) < 2 && (told == value || !matches!(value, 0 | 127));
        if self.told.is_some_and(still) {
            return None;
        }
        self.told = Some(value);
        self.told
    }

    pub fn turn(&self) -> Option<u8> {
        self.told
    }

    /// It was unplugged. True when that changes the side.
    pub fn forget(&mut self) -> bool {
        let before = self.at;
        self.told = None;
        self.at = None;
        before != self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Preset = Preset::Left;
    const T: Preset = Preset::Top;
    const R: Preset = Preset::Right;

    #[test]
    fn a_tremble_is_not_told() {
        let mut knob = Knob::default();
        assert_eq!(knob.turned(15), Some(15));
        for still in [15, 16, 14, 15] {
            assert_eq!(knob.turned(still), None);
        }
        assert_eq!(knob.turned(17), Some(17));
        // The ends are always reached.
        for (value, told) in [(1, Some(1)), (0, Some(0)), (0, None), (1, None)] {
            assert_eq!(knob.turned(value), told);
        }
        assert_eq!([126, 127].map(|v| knob.turned(v)), [Some(126), Some(127)]);
        knob.set(127);
        assert!(knob.forget());
        assert_eq!(knob.turn(), None);
        assert_eq!(knob.turned(127), Some(127));
    }

    #[test]
    fn borders_have_play() {
        for (before, value, after) in [
            (None, 0, L),
            (None, 64, T),
            (None, 127, R),
            (Some(L), 40, L),
            (Some(L), 41, T),
            (Some(T), 33, T),
            (Some(T), 32, L),
            (Some(T), 94, T),
            (Some(T), 95, R),
            (Some(R), 87, R),
            (Some(R), 86, T),
            (Some(L), 127, R),
            (Some(R), 0, L),
        ] {
            assert_eq!(side(before, value), after, "{before:?} {value}");
        }
    }

    #[test]
    fn shaking_at_a_border_changes_once() {
        let mut k = Knob::default();
        k.set(60);
        let changes = [34, 32, 35, 32, 38, 31, 39]
            .into_iter()
            .filter(|v| k.set(*v))
            .count();
        assert_eq!(changes, 1);
    }

    #[test]
    fn unplugged_is_nowhere() {
        let mut k = Knob::default();
        k.set(0);
        assert_eq!(k.side(), Some(L));
        assert!(k.forget());
        assert_eq!(k.side(), None);
        assert!(!k.forget());
    }
}
