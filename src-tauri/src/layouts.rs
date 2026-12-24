//! The built-in device layouts (the same JSON the window draws) and the lookup from a MIDI note
//! to "which device, which control". Mirrors src/js/devices.js.

use std::collections::HashMap;

use serde::Deserialize;

use crate::config::Instance;

#[derive(Debug, Deserialize)]
pub struct Match {
    /// Matches any port whose name contains this (case-insensitive).
    pub port: String,
    /// Also matches ports whose whole name is one of these (case-insensitive), e.g. the Windows name.
    #[serde(default, rename = "portExact")]
    pub port_exact: Vec<String>,
    pub channel: Option<u8>,
    /// Units of this model are told apart by `PortInfo::unit` where the system gives one (F-01).
    #[serde(default, rename = "byUnit")]
    pub by_unit: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub inactive: bool,
    pub note: Option<i32>,
    pub note_cw: Option<i32>,
    pub note_ccw: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct Layout {
    pub id: String,
    #[serde(rename = "match")]
    pub matcher: Match,
    pub controls: Vec<Control>,
}

/// Matches an exact port name, also allowing Windows' numeric duplicate prefix (e.g. `"2- SMC-PAD Pocket"`).
fn matches_port_exact(lower_name: &str, exact: &str) -> bool {
    let target = exact.to_lowercase();
    if lower_name == target {
        return true;
    }
    if let Some(prefix) = lower_name.strip_suffix(&target)
        && let Some(digits) = prefix.strip_suffix("- ")
    {
        return !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

impl Layout {
    pub fn port_matches(&self, port_name: &str) -> bool {
        let name = port_name.to_lowercase();
        name.contains(&self.matcher.port.to_lowercase())
            || self
                .matcher
                .port_exact
                .iter()
                .any(|p| matches_port_exact(&name, p))
    }
}

const BUILT_IN: &[&str] = &[
    include_str!("../../src/layouts/fm1.json"),
    include_str!("../../src/layouts/smc-pad-pocket.json"),
];

pub fn built_in() -> Vec<Layout> {
    BUILT_IN
        .iter()
        .map(|json| {
            serde_json::from_str(json).expect("built-in layout JSON is valid (checked by tests)")
        })
        .collect()
}

pub fn is_known_layout(id: &str) -> bool {
    built_in().iter().any(|l| l.id == id)
}

/// A control that received input. `key` is the binding key without the instance:
/// the control id, or `<id>:cw` / `<id>:ccw` for knob directions.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub instance: String,
    pub key: String,
    /// Knobs only send note-on, so they cannot be held or long-pressed.
    pub is_knob: bool,
}

impl Hit {
    pub fn binding_key(&self) -> String {
        format!("{}/{}", self.instance, self.key)
    }
}

/// What a note from a port is.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Hit(Hit),
    /// From a unit that no device is tied to yet: the device (its id) that is to be tied to it,
    /// and the control when the note is one of its.
    Bind(String, Option<Hit>),
    None,
}

impl Found {
    /// The control that was pressed, when the note is one.
    #[cfg(test)]
    pub fn hit(self) -> Option<Hit> {
        match self {
            Found::Hit(hit) | Found::Bind(_, Some(hit)) => Some(hit),
            _ => None,
        }
    }
}

/// For each instance (in order): layout position and note -> (control key, is_knob).
type IndexEntry = (Instance, usize, HashMap<i32, (String, bool)>);

/// Note lookup for the current set of devices.
pub struct Index {
    layouts: Vec<Layout>,
    entries: Vec<IndexEntry>,
}

impl Index {
    pub fn new(layouts: Vec<Layout>, instances: &[Instance]) -> Self {
        let mut entries = Vec::new();
        for inst in instances {
            let Some(li) = layouts.iter().position(|l| l.id == inst.layout) else {
                continue;
            };
            let mut notes = HashMap::new();
            for c in layouts[li].controls.iter().filter(|c| !c.inactive) {
                if c.kind == "knob" {
                    if let (Some(cw), Some(ccw)) = (c.note_cw, c.note_ccw) {
                        if let Some(n) = cw.checked_add(inst.shift) {
                            notes.insert(n, (format!("{}:cw", c.id), true));
                        }
                        if let Some(n) = ccw.checked_add(inst.shift) {
                            notes.insert(n, (format!("{}:ccw", c.id), true));
                        }
                    }
                } else if let Some(n) = c.note.and_then(|n| n.checked_add(inst.shift)) {
                    notes.insert(n, (c.id.clone(), false));
                }
            }
            entries.push((inst.clone(), li, notes));
        }
        Index { layouts, entries }
    }

    /// The control of one device that `note` on `channel` is.
    fn control(&self, entry: &IndexEntry, channel: u8, note: u8) -> Option<Hit> {
        let (inst, li, notes) = entry;
        let want = inst.channel.or(self.layouts[*li].matcher.channel);
        if want.is_some_and(|w| w != channel) {
            return None;
        }
        notes.get(&(note as i32)).map(|(key, is_knob)| Hit {
            instance: inst.id.clone(),
            key: key.clone(),
            is_knob: *is_knob,
        })
    }

    /// `unit`: the one the port belongs to, where the system tells (`PortInfo::unit`).
    pub fn find(&self, port_name: &str, unit: Option<&str>, channel: u8, note: u8) -> Found {
        for (li, layout) in self.layouts.iter().enumerate() {
            if !layout.port_matches(port_name) {
                continue;
            }
            let mut of_model = self.entries.iter().filter(|(_, l, _)| *l == li);
            let Some(unit) = unit.filter(|_| layout.matcher.by_unit) else {
                // Told apart by the notes they send (FM-1, and every model on Windows).
                return of_model
                    .find_map(|e| self.control(e, channel, note))
                    .map_or(Found::None, Found::Hit);
            };
            if let Some(known) = of_model
                .clone()
                .find(|(inst, _, _)| inst.unit.as_deref() == Some(unit))
            {
                return self
                    .control(known, channel, note)
                    .map_or(Found::None, Found::Hit);
            }
            // A unit no device is tied to: the first device still waiting for one takes it.
            return match of_model.find(|(inst, _, _)| inst.unit.is_none()) {
                Some(waiting) => {
                    Found::Bind(waiting.0.id.clone(), self.control(waiting, channel, note))
                }
                None => Found::None,
            };
        }
        Found::None
    }

    /// The registered devices that listen on this port.
    pub fn instances_on(&self, port_name: &str) -> Vec<String> {
        self.entries
            .iter()
            .filter(|(_, li, _)| self.layouts[*li].port_matches(port_name))
            .map(|(inst, _, _)| inst.id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn finds_fm1_and_both_smc_pads() {
        let mut devices = Config::default().devices;
        devices.push(Instance {
            name: "2".into(),
            shift: 16,
            ..Instance::new("smc-2", "smc-pad-pocket", "2")
        });
        let idx = Index::new(built_in(), &devices);
        let find = |port: &str, channel, note| match idx.find(port, None, channel, note) {
            Found::Hit(hit) => Some(hit),
            Found::None => None,
            bind => panic!("nothing is tied to a unit when the port names none: {bind:?}"),
        };
        assert_eq!(find("FM-1", 1, 41).unwrap().binding_key(), "fm1/btn.FX");
        let knob = find("FM-1", 1, 97).unwrap();
        assert_eq!(
            (knob.binding_key().as_str(), knob.is_knob),
            ("fm1/knob.KNOB1:ccw", true)
        );
        let port = "SINCO SMC-PAD Pocket-Master";
        assert_eq!(find(port, 10, 36).unwrap().binding_key(), "smc-1/pad.1");
        assert_eq!(find(port, 10, 55).unwrap().binding_key(), "smc-2/pad.4");
        assert_eq!(find("SINCO SMC-PAD Pocket-Private", 10, 36), None);
        // Windows port names: only the plain one (or `"2- "` numbered duplicate) carries the pads.
        assert_eq!(
            find("SMC-PAD Pocket", 10, 36).unwrap().binding_key(),
            "smc-1/pad.1"
        );
        assert_eq!(
            find("2- SMC-PAD Pocket", 10, 36).unwrap().binding_key(),
            "smc-1/pad.1"
        );
        assert_eq!(find("MIDIIN2 (SMC-PAD Pocket)", 10, 36), None);
        assert_eq!(find("MIDIIN3 (SMC-PAD Pocket)", 10, 36), None);
        assert_eq!(find("FM-1", 2, 41), None);
        assert_eq!(find("T16+3", 1, 41), None);
    }

    fn key(found: Found) -> Option<String> {
        match found {
            Found::Hit(hit) => Some(hit.binding_key()),
            _ => None,
        }
    }

    #[test]
    fn units_of_one_model_are_told_apart_by_the_unit_of_the_port() {
        const PORT: &str = "SINCO SMC-PAD Pocket-Master";
        let (a, b, c) = (Some("AAA"), Some("BBB"), Some("CCC"));
        let mut devices = Config::default().devices;
        devices[1].unit = a.map(String::from);
        devices.push(Instance {
            unit: b.map(String::from),
            shift: 16,
            ..Instance::new("smc-2", "smc-pad-pocket", "2")
        });
        let idx = Index::new(built_in(), &devices);
        // The same notes from both: each is its own device.
        assert_eq!(
            key(idx.find(PORT, a, 10, 36)).as_deref(),
            Some("smc-1/pad.1")
        );
        assert_eq!(
            key(idx.find(PORT, b, 10, 52)).as_deref(),
            Some("smc-2/pad.1")
        );
        // Notes of the other unit are not this one's, and nothing is tied anew for them.
        assert_eq!(idx.find(PORT, a, 10, 52), Found::None);
        assert_eq!(idx.find(PORT, b, 10, 36), Found::None);
        assert_eq!(idx.find(PORT, a, 9, 36), Found::None);
        // A unit nobody knows, and no device waiting for one.
        assert_eq!(idx.find(PORT, c, 10, 36), Found::None);
        // The other ports of the unit do not carry the pads.
        assert_eq!(
            idx.find("SINCO SMC-PAD Pocket-Private", a, 10, 36),
            Found::None
        );
        // The FM-1 is one only: whatever unit it is, it is the FM-1.
        assert_eq!(
            key(idx.find("FM-1", c, 1, 41)).as_deref(),
            Some("fm1/btn.FX")
        );
    }

    #[test]
    fn a_unit_nobody_knows_goes_to_the_first_device_waiting_for_one() {
        const PORT: &str = "SINCO SMC-PAD Pocket-Master";
        let mut devices = Config::default().devices;
        devices.push(Instance::new("smc-2", "smc-pad-pocket", "2"));
        let idx = Index::new(built_in(), &devices);
        let Found::Bind(id, hit) = idx.find(PORT, Some("AAA"), 10, 37) else {
            panic!("the first one waiting takes it");
        };
        assert_eq!((id.as_str(), hit.unwrap().key.as_str()), ("smc-1", "pad.2"));
        // A note that is not on the figure ties it all the same (the notes were changed).
        assert_eq!(
            idx.find(PORT, Some("AAA"), 10, 99),
            Found::Bind("smc-1".into(), None)
        );
        // Once the first is tied, the next unit goes to the second.
        devices[1].unit = Some("AAA".into());
        let idx = Index::new(built_in(), &devices);
        assert!(matches!(idx.find(PORT, Some("BBB"), 10, 36), Found::Bind(id, _) if id == "smc-2"));
        assert_eq!(
            key(idx.find(PORT, Some("AAA"), 10, 36)).as_deref(),
            Some("smc-1/pad.1")
        );
    }
}
