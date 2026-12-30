//! The MASTER knob of the FM-1: it sets one thing of Patty itself by how far it is turned.

use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer, Serialize};

/// What the knob sets. The same ids as in src/js/master.js.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MasterSwitch {
    /// The brightness of the screen of the FM-1, from off.
    Light,
    /// What the middle of that screen shows: the clock, the calendar, the picture, the cover.
    Main,
    /// The strips on that screen: none, the upper, both.
    Strips,
    /// The width of the cheat sheet of the FM-1.
    Size,
    /// How opaque the cheat sheet of the FM-1 is.
    Opacity,
    /// Nothing: the user turned it off. Also for one that only another version knows.
    #[default]
    #[serde(other)]
    None,
}

impl MasterSwitch {
    /// Until something is chosen. A turn hides or shows strips that are in use, and loses nothing.
    /// The same as in src/js/master.js.
    pub const FIRST: Self = Self::Strips;

    /// Nothing for anything that is no name: the rest of the settings must not be lost for it.
    pub fn read<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Self>, D::Error> {
        let value = Option::<serde_json::Value>::deserialize(from)?;
        Ok(value.map(|v| serde_json::from_value(v).unwrap_or_default()))
    }
}

/// What a turn of the knob came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// One of four, 0 on the left.
    Step(u8),
    /// So much further, for something without steps.
    Glide(Glide),
}

/// A turn from one place of the knob to another, 0 to 127.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glide {
    pub from: u8,
    pub to: u8,
}

impl Glide {
    /// Where `level` (0 to 1) gets to. It may have been set elsewhere, away from where the knob is:
    /// it goes on from there, always the way the knob is turned, and what is left of the level goes
    /// with what is left of the turn. So both ends are always reached, and nothing jumps.
    pub fn on(self, level: f64) -> f64 {
        let (from, to) = (f64::from(self.from.min(127)), f64::from(self.to.min(127)));
        let level = level.clamp(0.0, 1.0);
        if to > from {
            1.0 - (1.0 - level) * (127.0 - to) / (127.0 - from)
        } else if to < from {
            level * to / from
        } else {
            level
        }
    }
}

/// Turns that were not carried out yet, all of one thing.
pub type Waiting<T> = Option<(T, Vec<Glide>)>;

/// Puts a turn after those that wait, if any; true when there was one. It becomes one with the last
/// when it goes on the same way. There and back is not the same as never turned.
pub fn put_after<T: PartialEq>(waiting: &mut Waiting<T>, what: T, turn: Glide) -> bool {
    let Some((same, turns)) = waiting.as_mut().filter(|(same, _)| *same == what) else {
        return waiting.replace((what, vec![turn])).is_some();
    };
    debug_assert!(*same == what);
    match turns.last_mut() {
        Some(last) if last.to == turn.from && (last.to > last.from) == (turn.to > turn.from) => {
            last.to = turn.to;
        }
        _ => turns.push(turn),
    }
    true
}

/// Where the next step begins. The outer two are about level, measured as 13 to 15 on the left and
/// 112 on the right: a hand need not go to the very end. The same as in src/js/master.js.
const STEPS: [u8; 3] = [22, 64, 108];
/// How far it has to come back before the step before begins again: at a border it trembles.
const BACK: u8 = 4;
/// A knob at rest trembles too. It has to go further than this before a level follows it.
const REST: u8 = 3;
/// It is at rest once it was still this long.
const STILL: Duration = Duration::from_secs(1);

/// Where the knob is.
#[derive(Debug, Default)]
pub struct Lever {
    /// `None` until its place is known.
    step: Option<u8>,
    /// Its turn, 0 to 127, as it was last told to the page.
    told: Option<u8>,
    /// Where it came to rest, or was first heard of.
    rest: Option<u8>,
    /// The last turn that a level followed.
    followed: Option<Instant>,
    /// Where it was when it was last seen to move.
    moved: Option<u8>,
}

impl Lever {
    /// What to set, when it was turned far enough for that. Where it is when it is first heard of,
    /// after the start or when it is plugged in, sets nothing: the last setting stays.
    pub fn set(&mut self, what: MasterSwitch, value: u8, now: Instant) -> Option<Turn> {
        let step = self.step_to(value);
        let level = self.level_to(value, now);
        match what {
            MasterSwitch::Light | MasterSwitch::Main | MasterSwitch::Strips => step.map(Turn::Step),
            MasterSwitch::Size | MasterSwitch::Opacity => level.map(Turn::Glide),
            MasterSwitch::None => None,
        }
    }

    /// Whether it is being turned, and does not only tremble. Coming to the next step (`stepped`)
    /// always counts.
    pub fn moves(&mut self, value: u8, stepped: bool) -> bool {
        let far = stepped || self.moved.is_none_or(|at| at.abs_diff(value) > REST);
        if far {
            self.moved = Some(value);
        }
        far
    }

    fn step_to(&mut self, value: u8) -> Option<u8> {
        let Some(before) = self.step else {
            self.step = Some(STEPS.iter().filter(|from| value >= **from).count() as u8);
            return None;
        };
        let mut step = usize::from(before);
        while step < STEPS.len() && value >= STEPS[step] {
            step += 1;
        }
        while step > 0 && value < STEPS[step - 1] - BACK {
            step -= 1;
        }
        self.step = Some(step as u8);
        (step as u8 != before).then_some(step as u8)
    }

    fn level_to(&mut self, value: u8, now: Instant) -> Option<Glide> {
        let rest = *self.rest.get_or_insert(value);
        let turning = self
            .followed
            .is_some_and(|at| now.saturating_duration_since(at) < STILL);
        // The ends are always reached.
        if !turning && rest.abs_diff(value) <= REST && !matches!(value, 0 | 127) {
            return None;
        }
        if rest == value {
            return None;
        }
        self.rest = Some(value);
        self.followed = Some(now);
        Some(Glide {
            from: rest,
            to: value,
        })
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

    /// It was unplugged. True when its turn was known.
    pub fn forget(&mut self) -> bool {
        std::mem::take(self).told.is_some()
    }
}

/// The whole screen takes about 0.7 s to change: only where the knob stops is shown, not what it
/// goes past.
const SETTLE: Duration = Duration::from_millis(200);

/// What is to be set, and is not yet.
#[derive(Clone, Debug, PartialEq)]
enum Next {
    Step(MasterSwitch, u8),
    Glides(Waiting<MasterSwitch>),
}

struct Wanted {
    next: Option<Next>,
    /// Whether a thread is at it.
    busy: bool,
    /// When the knob was last turned.
    moved: Option<Instant>,
}

static WANTED: Mutex<Wanted> = Mutex::new(Wanted {
    next: None,
    busy: false,
    moved: None,
});

fn wanted() -> MutexGuard<'static, Wanted> {
    WANTED.lock().unwrap_or_else(|p| p.into_inner())
}

/// Held while something is taken from `WANTED` and carried out.
static CARRYING: Mutex<()> = Mutex::new(());

fn carrying() -> MutexGuard<'static, ()> {
    CARRYING.lock().unwrap_or_else(|p| p.into_inner())
}

/// After `drop_all`: waits until what was being set already is set, so that what comes next is the later one.
pub fn wait_until_set() {
    drop(carrying());
}

/// Sets what still waits, at once: Patty is about to end.
pub fn finish() {
    let _carrying = carrying();
    let next = wanted().next.take();
    if let Some(Err(e)) = next.map(carry_out) {
        eprintln!("Patty: the MASTER knob could not set anything: {e}");
    }
}

/// The knob is being turned: what it goes past is not shown.
pub fn moving() {
    wanted().moved = Some(Instant::now());
}

/// The screen was set elsewhere: that is the later one.
pub fn drop_steps() {
    let mut wanted = wanted();
    if matches!(wanted.next, Some(Next::Step(..))) {
        wanted.next = None;
    }
}

/// The knob is for something else from now on, or gone.
pub fn drop_all() {
    wanted().next = None;
}

/// How long to wait before it is carried out.
fn wait_for(next: &Next, moved: Option<Instant>, now: Instant) -> Duration {
    match (next, moved) {
        (Next::Step(MasterSwitch::Main, _), Some(at)) => {
            SETTLE.saturating_sub(now.saturating_duration_since(at))
        }
        _ => Duration::ZERO,
    }
}

fn put(waiting: Option<Next>, what: MasterSwitch, turn: Turn) -> Next {
    match turn {
        Turn::Step(step) => Next::Step(what, step),
        Turn::Glide(turn) => {
            let mut turns = match waiting {
                Some(Next::Glides(turns)) => turns,
                _ => None,
            };
            put_after(&mut turns, what, turn);
            Next::Glides(turns)
        }
    }
}

fn carry_out(next: Next) -> Result<(), String> {
    match next {
        Next::Step(what, step) => crate::set_by_master(what, Turn::Step(step)),
        Next::Glides(turns) => turns.map_or(Ok(()), |(what, turns)| {
            (turns.into_iter()).try_for_each(|t| crate::set_by_master(what, Turn::Glide(t)))
        }),
    }
}

/// Sets it away from the thread the signals come in on: a file is saved. When the knob goes on
/// meanwhile, only where it got to counts.
pub fn set_soon(what: MasterSwitch, turn: Turn) {
    {
        let mut wanted = wanted();
        wanted.next = Some(put(wanted.next.take(), what, turn));
        if std::mem::replace(&mut wanted.busy, true) {
            return;
        }
    }
    let started = thread::Builder::new()
        .name("patty-master".into())
        .spawn(|| {
            loop {
                let carrying = carrying();
                let next = {
                    let mut wanted = wanted();
                    let Some(next) = wanted.next.take() else {
                        wanted.busy = false;
                        return;
                    };
                    let wait = wait_for(&next, wanted.moved, Instant::now());
                    if !wait.is_zero() {
                        // It stays there meanwhile, to be replaced or dropped.
                        wanted.next = Some(next);
                        drop(wanted);
                        drop(carrying);
                        thread::sleep(wait);
                        continue;
                    }
                    next
                };
                if let Err(e) = carry_out(next) {
                    eprintln!("Patty: the MASTER knob could not set anything: {e}");
                }
            }
        });
    if let Err(e) = started {
        let mut wanted = wanted();
        (wanted.next, wanted.busy) = (None, false);
        eprintln!("Patty: could not start the thread of the MASTER knob: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: [u8; 0] = [];

    fn steps(values: &[u8]) -> Vec<u8> {
        let mut lever = Lever::default();
        let now = Instant::now();
        values
            .iter()
            .filter_map(|v| lever.set(MasterSwitch::Light, *v, now))
            .map(|turn| match turn {
                Turn::Step(step) => step,
                Turn::Glide(_) => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn four_steps_from_level_to_level() {
        assert_eq!(steps(&[0, 15, 21, 22, 63, 64, 107, 108, 127]), [1, 2, 3]);
        assert_eq!(steps(&[127, 112, 100, 63, 59, 20, 15, 0]), [2, 1, 0]);
        // Turned so fast that nothing in between is heard.
        assert_eq!(steps(&[63, 0, 127, 0]), [0, 3, 0]);
    }

    #[test]
    fn a_tremble_at_a_border_changes_nothing_more() {
        assert_eq!(steps(&[50, 64, 63, 65, 62, 60, 64]), [2]);
        assert_eq!(steps(&[50, 64, 59, 63]), [2, 1]);
        assert_eq!(steps(&[30, 18, 17, 19, 21]), [0]);
    }

    #[test]
    fn where_it_is_at_first_sets_nothing() {
        assert_eq!(steps(&[0, 5, 0]), NOTHING);
        assert_eq!(steps(&[127, 120]), NOTHING);
        let (mut lever, now) = (Lever::default(), Instant::now());
        for what in [MasterSwitch::Light, MasterSwitch::Size] {
            assert_eq!(lever.set(what, 63, now), None);
            lever.forget(); // plugged in again, turned meanwhile
            assert_eq!(lever.set(what, 127, now), None);
            assert!(lever.set(what, 0, now).is_some());
            lever.forget();
        }
    }

    #[test]
    fn a_level_follows_a_turn_and_not_a_tremble() {
        let (mut lever, start) = (Lever::default(), Instant::now());
        let mut at = |value, ms| {
            lever.set(
                MasterSwitch::Opacity,
                value,
                start + Duration::from_millis(ms),
            )
        };
        let glide = |from, to| Some(Turn::Glide(Glide { from, to }));
        assert_eq!(at(60, 0), None);
        assert_eq!(at(61, 20), None);
        assert_eq!(at(63, 40), None);
        assert_eq!(at(64, 60), glide(60, 64));
        // Then every bit of the turn, up to the ends.
        assert_eq!(at(65, 80), glide(64, 65));
        assert_eq!(at(127, 100), glide(65, 127));
        assert_eq!(at(127, 120), None);
        // At rest again: it may have been set elsewhere meanwhile.
        assert_eq!(at(125, 2000), None);
        assert_eq!(at(0, 2020), glide(127, 0));
        // The last bit up to an end counts, however small.
        assert_eq!(at(2, 4000), None);
        assert_eq!(at(5, 4020), glide(0, 5));
        assert_eq!(at(2, 4040), glide(5, 2));
        assert_eq!(at(0, 9000), glide(2, 0));
    }

    #[test]
    fn a_level_goes_on_from_what_it_was_set_to_elsewhere() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
        let on = |from, to, level| Glide { from, to }.on(level);
        // It goes with the knob when it was with it.
        near(on(63, 100, 63.0 / 127.0), 100.0 / 127.0);
        near(on(63, 20, 63.0 / 127.0), 20.0 / 127.0);
        // Set to a fifth with the mouse: right is more, left is less, and both ends are reached.
        assert!(on(100, 101, 0.2) > 0.2 && on(100, 99, 0.2) < 0.2);
        near(on(100, 127, 0.2), 1.0);
        near(on(100, 0, 0.2), 0.0);
        // In many bits it comes to the same as in one.
        let bits = (100..120).fold(0.2, |level, at| on(at, at + 1, level));
        near(bits, on(100, 120, 0.2));
        // From an end there is only one way.
        near(on(127, 126, 0.0), 0.0);
        near(on(0, 0, 0.7), 0.7);
        near(on(0, 1, 1.0), 1.0);
    }

    #[test]
    fn turns_that_wait_become_one() {
        let glide = |from, to| Glide { from, to };
        let mut waiting = None;
        assert!(!put_after(&mut waiting, 'a', glide(10, 20)));
        assert!(put_after(&mut waiting, 'a', glide(20, 25)));
        assert_eq!(waiting, Some(('a', vec![glide(10, 25)])));
        // There and back: from 40%, right to the end and back to the middle is not 40% again.
        assert!(put_after(&mut waiting, 'a', glide(25, 12)));
        assert!(put_after(&mut waiting, 'a', glide(12, 11)));
        assert_eq!(waiting, Some(('a', vec![glide(10, 25), glide(25, 11)])));
        assert!(put_after(&mut waiting, 'b', glide(11, 26)));
        assert_eq!(waiting, Some(('b', vec![glide(11, 26)])));
    }

    #[test]
    fn the_middle_changes_once_the_knob_is_still() {
        let now = Instant::now();
        let ago = |ms| now.checked_sub(Duration::from_millis(ms));
        let main = Next::Step(MasterSwitch::Main, 1);
        assert_eq!(wait_for(&main, ago(0), now), SETTLE);
        assert_eq!(wait_for(&main, ago(150), now), Duration::from_millis(50));
        assert_eq!(wait_for(&main, ago(200), now), Duration::ZERO);
        let light = Next::Step(MasterSwitch::Light, 1);
        assert_eq!(wait_for(&light, ago(0), now), Duration::ZERO);
        // Turned on within one step it is still being turned; trembling it is not.
        let mut lever = Lever::default();
        let moves = [22, 24, 26, 30, 31, 29, 33, 34].map(|v| lever.moves(v, false));
        assert_eq!(moves, [true, false, true, true, false, false, false, true]);
        // One further can be the next step: that is not to be shown before it is still either.
        assert!(!lever.moves(35, false));
        assert!(lever.moves(36, true));
    }

    #[test]
    fn a_switch_that_is_no_name_is_none() {
        let read = |json: &str| {
            let text = format!(r#"{{"devices":[],"profiles":[],"masterSwitch":{json}}}"#);
            let mut all = serde_json::to_value(crate::config::Config::default()).unwrap();
            all["masterSwitch"] =
                serde_json::from_str::<serde_json::Value>(&text).unwrap()["masterSwitch"].clone();
            serde_json::from_value::<crate::config::Config>(all)
                .unwrap()
                .master_switch
        };
        for odd in ["true", "3", "[]", "{}", r#""later""#] {
            assert_eq!(read(odd), Some(MasterSwitch::None), "{odd}");
        }
        assert_eq!(read(r#""light""#), Some(MasterSwitch::Light));
        assert_eq!(read("null"), None);
    }

    #[test]
    fn the_first_one_waits_for_a_turn_as_well() {
        let (mut lever, now) = (Lever::default(), Instant::now());
        for value in [5, 6, 5] {
            assert_eq!(lever.set(MasterSwitch::FIRST, value, now), None);
        }
        assert_eq!(lever.set(MasterSwitch::FIRST, 30, now), Some(Turn::Step(1)));
    }

    #[test]
    fn none_sets_nothing() {
        let (mut lever, now) = (Lever::default(), Instant::now());
        for value in [0, 127, 0] {
            assert_eq!(lever.set(MasterSwitch::None, value, now), None);
        }
        // Chosen now: only the next turn counts.
        assert_eq!(lever.set(MasterSwitch::Light, 5, now), None);
    }

    #[test]
    fn a_tremble_is_not_told() {
        let mut lever = Lever::default();
        assert_eq!(lever.turned(15), Some(15));
        for still in [15, 16, 14, 15] {
            assert_eq!(lever.turned(still), None);
        }
        assert_eq!(lever.turned(17), Some(17));
        // The ends are always reached.
        for (value, told) in [(1, Some(1)), (0, Some(0)), (0, None), (1, None)] {
            assert_eq!(lever.turned(value), told);
        }
        assert!(lever.forget());
        assert_eq!((lever.turn(), lever.forget()), (None, false));
    }

    #[test]
    fn one_from_another_version_sets_nothing() {
        let read = |s: &str| serde_json::from_str::<MasterSwitch>(s).unwrap();
        assert_eq!(read(r#""light""#), MasterSwitch::Light);
        assert_eq!(read(r#""opacity""#), MasterSwitch::Opacity);
        assert_eq!(read(r#""none""#), MasterSwitch::None);
        assert_eq!(read(r#""later""#), MasterSwitch::None);
        assert_eq!(
            serde_json::to_string(&MasterSwitch::None).unwrap(),
            r#""none""#
        );
    }
}
