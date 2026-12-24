//! Turns "control pressed / released" into effects, following the bindings. Pure state machine
//! (time is passed in), so tap, hold and long press can be tested without a keyboard.
//!
//! - press only, tap: fire on press (knobs fire once per detent).
//! - press only, hold (hotkeys only): key down on press, key up on release.
//! - with a long press: nothing on press. Released before the threshold -> the press action;
//!   still held at the threshold -> the long-press action (and nothing on release).
//!
//! Hotkeys are turned into key events here and posted at once. Other actions (menu, mouse,
//! text, sequence) are handed over as `Effect::Run` and run on the executor thread.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::config::{Action, Binding};
use crate::keymap::{self, Modifier};

#[derive(Clone, Debug, PartialEq)]
pub struct KeyEvent {
    pub code: u16,
    pub down: bool,
    /// Modifiers active for this event.
    pub mods: Vec<Modifier>,
    /// ⇧⌃⌥⌘ themselves: posted as a flags change, not a key press.
    pub modifier_key: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Keys(Vec<KeyEvent>),
    Run(Action),
}

/// What a press did, for the window's log.
#[derive(Clone, Debug, PartialEq)]
pub enum Fired {
    Press,
    LongPress,
    HoldStart,
    HoldEnd,
}

#[derive(Default)]
pub struct Engine {
    /// Hotkeys held down (hold actions), by binding key.
    held: HashMap<String, Action>,
    /// Controls waiting to see if they become a long press: binding key -> (deadline, binding).
    pending: HashMap<String, (Instant, Binding)>,
}

pub type Output = (Vec<Effect>, Option<Fired>);

impl Engine {
    pub fn press(
        &mut self,
        key: &str,
        binding: Option<&Binding>,
        is_knob: bool,
        now: Instant,
        long_ms: u32,
    ) -> Output {
        let Some(b) = binding else {
            return (vec![], None);
        };
        if self.held.contains_key(key) || self.pending.contains_key(key) {
            return (vec![], None); // repeated note-on without note-off
        }
        if b.long_press.is_some() && !is_knob {
            self.pending.insert(
                key.to_string(),
                (now + Duration::from_millis(long_ms as u64), b.clone()),
            );
            return (vec![], None);
        }
        match &b.press {
            Some(a) if a.is_hold() && !is_knob => {
                self.held.insert(key.to_string(), a.clone());
                (vec![Effect::Keys(key_down(a))], Some(Fired::HoldStart))
            }
            Some(a) => {
                let n = if is_knob && a.allows_knob_repeat() {
                    b.repeat_count()
                } else {
                    1
                };
                (vec![run(a); n], Some(Fired::Press))
            }
            None => (vec![], None),
        }
    }

    /// Whether the control is held down or waiting to become a long press.
    pub fn is_active(&self, key: &str) -> bool {
        self.held.contains_key(key) || self.pending.contains_key(key)
    }

    pub fn release(&mut self, key: &str) -> Output {
        if let Some((_, b)) = self.pending.remove(key) {
            // Released before the threshold: a short press.
            return match &b.press {
                Some(a) => (vec![run(a)], Some(Fired::Press)),
                None => (vec![], None),
            };
        }
        match self.held.remove(key) {
            Some(a) => (vec![Effect::Keys(self.ups_of(&a))], Some(Fired::HoldEnd)),
            None => (vec![], None),
        }
    }

    /// Key-ups of a hold that ended, without the keys another control still holds.
    fn ups_of(&self, a: &Action) -> Vec<KeyEvent> {
        let still: Vec<u16> = self
            .held
            .values()
            .flat_map(key_down)
            .map(|e| e.code)
            .collect();
        let mut ups = key_up(a);
        ups.retain(|e| !still.contains(&e.code));
        ups
    }

    /// Ends one control without running anything: its device is gone.
    pub fn cancel(&mut self, key: &str) -> Vec<KeyEvent> {
        self.pending.remove(key);
        match self.held.remove(key) {
            Some(a) => self.ups_of(&a),
            None => vec![],
        }
    }

    /// Fires long presses whose time has come. Returns (binding key, effect) for each.
    pub fn tick(&mut self, now: Instant) -> Vec<(String, Effect)> {
        let due: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, (t, _))| *t <= now)
            .map(|(k, _)| k.clone())
            .collect();
        due.into_iter()
            .filter_map(|k| {
                let (_, b) = self.pending.remove(&k)?;
                b.long_press.as_ref().map(|a| (k, run(a)))
            })
            .collect()
    }

    /// The earliest long-press deadline, so the caller knows when to call `tick`.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.pending.values().map(|(t, _)| *t).min()
    }

    /// Releases everything held (device unplugged, bindings replaced, quitting).
    pub fn release_all(&mut self) -> Vec<KeyEvent> {
        self.pending.clear();
        let held: Vec<Action> = self.held.drain().map(|(_, a)| a).collect();
        held.iter().flat_map(key_up).collect()
    }

    /// Modifiers currently held by hold actions (their own modifiers and modifier keys held alone).
    pub fn held_modifiers(&self) -> Vec<Modifier> {
        let mut out: Vec<Modifier> = Vec::new();
        for a in self.held.values() {
            if let Action::Key { key, mods, .. } = a {
                out.extend(mods.iter().copied());
                out.extend(keymap::modifier_of(key));
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// A hotkey becomes key events right away; anything else goes to the executor.
fn run(a: &Action) -> Effect {
    match a {
        Action::Key { .. } => Effect::Keys(tap(a)),
        other => Effect::Run(other.clone()),
    }
}

fn sorted_mods(mods: &[Modifier]) -> Vec<Modifier> {
    Modifier::ALL
        .into_iter()
        .filter(|m| mods.contains(m))
        .collect()
}

/// Modifiers go down first and come up last, like a person would. Non-key actions give nothing.
pub fn key_down(a: &Action) -> Vec<KeyEvent> {
    let Action::Key { key, mods, .. } = a else {
        return vec![];
    };
    let mut active = Vec::new();
    let mut out = Vec::new();
    for m in sorted_mods(mods) {
        active.push(m);
        out.push(KeyEvent {
            code: m.mac_code(),
            down: true,
            mods: active.clone(),
            modifier_key: true,
        });
    }
    let code = keymap::mac_code(key).unwrap_or(0);
    match keymap::modifier_of(key) {
        Some(m) => {
            active.push(m);
            out.push(KeyEvent {
                code,
                down: true,
                mods: active,
                modifier_key: true,
            });
        }
        None => out.push(KeyEvent {
            code,
            down: true,
            mods: active,
            modifier_key: false,
        }),
    }
    out
}

pub fn key_up(a: &Action) -> Vec<KeyEvent> {
    let Action::Key { key, mods, .. } = a else {
        return vec![];
    };
    let mut active = sorted_mods(mods);
    let code = keymap::mac_code(key).unwrap_or(0);
    let mut out = vec![KeyEvent {
        code,
        down: false,
        mods: active.clone(),
        modifier_key: keymap::modifier_of(key).is_some(),
    }];
    for m in sorted_mods(mods).into_iter().rev() {
        active.retain(|x| *x != m);
        out.push(KeyEvent {
            code: m.mac_code(),
            down: false,
            mods: active.clone(),
            modifier_key: true,
        });
    }
    out
}

pub fn tap(a: &Action) -> Vec<KeyEvent> {
    let mut e = key_down(a);
    e.extend(key_up(a));
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: &str, mods: &[Modifier], hold: bool) -> Action {
        Action::Key {
            key: k.into(),
            mods: mods.to_vec(),
            hold,
        }
    }

    fn keys(out: &Output) -> Vec<KeyEvent> {
        out.0
            .iter()
            .flat_map(|e| match e {
                Effect::Keys(k) => k.clone(),
                Effect::Run(_) => vec![],
            })
            .collect()
    }

    #[test]
    fn tap_sends_modifiers_around_the_key() {
        let b = Binding {
            press: Some(key("KeyZ", &[Modifier::Shift, Modifier::Cmd], false)),
            ..Default::default()
        };
        let mut e = Engine::default();
        let out = e.press("fm1/btn.FX", Some(&b), false, Instant::now(), 300);
        assert_eq!(out.1, Some(Fired::Press));
        let ev = keys(&out);
        let codes: Vec<(u16, bool)> = ev.iter().map(|k| (k.code, k.down)).collect();
        assert_eq!(
            codes,
            vec![
                (0x38, true),
                (0x37, true),
                (0x06, true),
                (0x06, false),
                (0x37, false),
                (0x38, false)
            ]
        );
        assert_eq!(ev[2].mods, vec![Modifier::Shift, Modifier::Cmd]);
        assert_eq!(e.release("fm1/btn.FX"), (vec![], None));
    }

    #[test]
    fn a_key_held_by_two_controls_goes_up_once() {
        let b = Binding {
            press: Some(key("KeyZ", &[Modifier::Cmd], true)),
            ..Default::default()
        };
        let mut e = Engine::default();
        e.press("a", Some(&b), false, Instant::now(), 300);
        e.press("b", Some(&b), false, Instant::now(), 300);
        assert!(keys(&e.release("a")).is_empty());
        assert_eq!(keys(&e.release("b")).len(), 2);
        e.press("a", Some(&b), false, Instant::now(), 300);
        e.press("b", Some(&b), false, Instant::now(), 300);
        assert!(e.cancel("a").is_empty());
        assert_eq!(e.cancel("b").len(), 2);
    }

    #[test]
    fn hold_presses_until_release() {
        let b = Binding {
            press: Some(key("AltLeft", &[], true)),
            ..Default::default()
        };
        let mut e = Engine::default();
        let down = keys(&e.press("k", Some(&b), false, Instant::now(), 300));
        assert_eq!(down.len(), 1);
        assert!(down[0].down && down[0].modifier_key);
        assert_eq!(e.held_modifiers(), vec![Modifier::Alt]);
        let out = e.release("k");
        assert_eq!(out.1, Some(Fired::HoldEnd));
        assert!(!keys(&out)[0].down);
        assert!(e.held_modifiers().is_empty());
    }

    #[test]
    fn long_press_waits_for_the_threshold() {
        let b = Binding {
            press: Some(key("KeyA", &[], false)),
            long_press: Some(Action::Text { text: "x".into() }),
            ..Default::default()
        };
        let t0 = Instant::now();
        let mut e = Engine::default();
        // Short press: nothing on press, the press action on release.
        assert!(e.press("k", Some(&b), false, t0, 300).0.is_empty());
        let out = e.release("k");
        assert_eq!((keys(&out)[0].code, out.1), (0x00, Some(Fired::Press)));
        // Long press: fires at the deadline, nothing on release.
        e.press("k", Some(&b), false, t0, 300);
        assert!(e.tick(t0 + Duration::from_millis(299)).is_empty());
        assert_eq!(e.next_deadline(), Some(t0 + Duration::from_millis(300)));
        let fired = e.tick(t0 + Duration::from_millis(300));
        assert_eq!(
            fired,
            vec![(
                "k".to_string(),
                Effect::Run(Action::Text { text: "x".into() })
            )]
        );
        assert_eq!(e.release("k"), (vec![], None));
    }

    #[test]
    fn other_actions_go_to_the_executor() {
        let menu = Action::Menu {
            path: vec!["ファイル".into(), "保存".into()],
        };
        let b = Binding {
            press: Some(menu.clone()),
            ..Default::default()
        };
        let mut e = Engine::default();
        assert_eq!(
            e.press("k", Some(&b), false, Instant::now(), 300),
            (vec![Effect::Run(menu)], Some(Fired::Press))
        );
        assert_eq!(e.release("k"), (vec![], None));
    }

    #[test]
    fn knob_repeat_sends_the_action_n_times_buttons_once() {
        let b = Binding {
            press: Some(Action::Menu {
                path: vec!["A".into()],
            }),
            repeat: Some(3),
            ..Default::default()
        };
        let mut e = Engine::default();
        assert_eq!(
            e.press("fm1/knob.KNOB1:cw", Some(&b), true, Instant::now(), 300)
                .0
                .len(),
            3
        );
        assert_eq!(
            e.press("fm1/btn.X", Some(&b), false, Instant::now(), 300)
                .0
                .len(),
            1
        );
    }

    #[test]
    fn knob_repeat_runs_once_for_music_memo_url_open_and_repeats_for_key_and_media() {
        let mut e = Engine::default();
        let single_actions = [
            Action::Music {
                service: crate::config::MusicService::Spotify,
                kind: crate::config::MusicKind::Track,
                id: "4cOdK2wGLETKBW3PvgPWqT".into(),
                name: "Song".into(),
                artist: String::new(),
            },
            Action::Memo,
            Action::Url {
                url: "https://example.com".into(),
            },
            Action::Open {
                target: "/Applications/Safari.app".into(),
                folder: false,
            },
        ];
        for action in single_actions {
            let b = Binding {
                press: Some(action.clone()),
                repeat: Some(4),
                ..Default::default()
            };
            let (effects, fired) = e.press("k:cw", Some(&b), true, Instant::now(), 300);
            assert_eq!(effects.len(), 1, "expected 1 effect for {action:?}");
            assert_eq!(fired, Some(Fired::Press));
            e.release("k:cw");
        }

        let repeatable_actions = [
            Action::Key {
                key: "KeyA".into(),
                mods: vec![],
                hold: false,
            },
            Action::Media {
                key: crate::config::MediaKey::Next,
            },
        ];
        for action in repeatable_actions {
            let b = Binding {
                press: Some(action.clone()),
                repeat: Some(4),
                ..Default::default()
            };
            let (effects, fired) = e.press("k:cw", Some(&b), true, Instant::now(), 300);
            assert_eq!(effects.len(), 4, "expected 4 effects for {action:?}");
            assert_eq!(fired, Some(Fired::Press));
            e.release("k:cw");
        }
    }

    #[test]
    fn knobs_fire_at_once_even_with_a_long_press() {
        let b = Binding {
            press: Some(key("KeyA", &[], false)),
            long_press: Some(key("KeyB", &[], false)),
            ..Default::default()
        };
        let mut e = Engine::default();
        assert_eq!(
            keys(&e.press("fm1/knob.KNOB1:cw", Some(&b), true, Instant::now(), 300)).len(),
            2
        );
    }

    #[test]
    fn release_all_lets_go_of_held_keys_and_cancels_pending_long_press() {
        let hold_b = Binding {
            press: Some(key("Space", &[Modifier::Cmd], true)),
            ..Default::default()
        };
        let long_b = Binding {
            press: Some(key("KeyA", &[], false)),
            long_press: Some(key("KeyB", &[], false)),
            ..Default::default()
        };
        let mut e = Engine::default();
        let t0 = Instant::now();
        e.press("hold", Some(&hold_b), false, t0, 300);
        e.press("long", Some(&long_b), false, t0, 300);
        assert!(e.next_deadline().is_some());

        let up = e.release_all();
        assert_eq!(up.iter().filter(|k| !k.down).count(), 2);
        assert!(e.held_modifiers().is_empty());
        assert_eq!(e.next_deadline(), None);
        // After disconnect/release_all, advancing past the long-press threshold must not fire it.
        assert!(e.tick(t0 + Duration::from_secs(1)).is_empty());
    }
}
