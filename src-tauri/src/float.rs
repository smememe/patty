//! Floating picture of a device with its assignments, kept above every app (macOS & Windows).
//!
//! The page renders one PNG per device and profile and hands them over; this side only swaps the
//! picture when another app comes to the front. While it is off there is no window and no observer.

use crate::i18n::t;
use crate::tf;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::config::{COMMON_PROFILE, Config, device_of, split_preset};
use crate::master::Glide;
use crate::runtime::Shared;

/// Held from a change of the settings until it is in float.json, so the file gets the latest one.
/// Whether the file still holds what could not be read.
#[cfg(any(target_os = "macos", target_os = "windows"))]
static SAVING: Mutex<bool> = Mutex::new(false);

/// Tells the page what is on. Read when it is told: of two changes at once, the later one stays.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn tell(app: &tauri::AppHandle) {
    use crate::MainEvents;
    let handle = app.clone();
    let told = app.run_on_main_thread(move || {
        if let Some(view) = view() {
            let _ = handle.emit_main("float-state", view);
        }
        crate::show_floats_in_tray(&handle);
    });
    if let Err(e) = told {
        eprintln!("Patty: could not tell what cheat sheets are on: {e}");
    }
}

/// Before the page has told which devices there are.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn config_devices(shared: &Shared) -> Vec<Device> {
    let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
    rt.config
        .devices
        .iter()
        .map(|d| Device {
            id: d.id.clone(),
            name: d.name.clone(),
        })
        .collect()
}

pub const OPACITY_MIN: u8 = 20;
pub const OPACITY_MAX: u8 = 100;

/// Saved next to config.json as float.json: it belongs to this Mac, so it is not part of exports.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub on: bool,
    /// Above the windows of every app; otherwise among them, like a window.
    pub front: bool,
    /// Clicking a control in the picture runs it.
    pub buttons: bool,
    /// What the FM-1 shows on its screen is in the picture too.
    pub screen: bool,
    /// Percent, of the windows that have none of their own below.
    pub opacity: u8,
    /// Percent, of the window of each device where it was changed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub opacities: BTreeMap<String, u8>,
    /// Ids of the devices to show, each in its own window; empty for the first one.
    pub devices: Vec<String>,
    /// Where the window of each device was left.
    pub places: BTreeMap<String, Place>,
    /// From when there was one window: its device and place, moved into the two above.
    #[serde(skip_serializing)]
    device: Option<String>,
    #[serde(flatten, skip_serializing)]
    old_place: OldPlace,
}

/// Left and top edge in screen coordinates (macOS: origin at the bottom left), and the width.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f64,
    pub top: f64,
    pub width: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct OldPlace {
    x: Option<f64>,
    top: Option<f64>,
    width: Option<f64>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            on: false,
            front: true,
            buttons: false,
            screen: false,
            opacity: 80,
            opacities: BTreeMap::new(),
            devices: Vec::new(),
            places: BTreeMap::new(),
            device: None,
            old_place: OldPlace::default(),
        }
    }
}

impl Settings {
    #[cfg(any(target_os = "macos", target_os = "windows", test))]
    fn load(path: &std::path::Path) -> (Self, bool) {
        let (settings, unread) = crate::memo::read_or_default::<Settings>(path);
        (settings.sanitized(), unread)
    }

    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn sanitized(mut self) -> Self {
        self.opacity = self.opacity.clamp(OPACITY_MIN, OPACITY_MAX);
        for v in self.opacities.values_mut() {
            *v = (*v).clamp(OPACITY_MIN, OPACITY_MAX);
        }
        if let Some(device) = self.device.take()
            && self.devices.is_empty()
        {
            self.devices.push(device);
        }
        self.places
            .retain(|_, p| p.x.is_finite() && p.top.is_finite() && p.width.is_finite());
        for p in self.places.values_mut() {
            p.width = p.width.clamp(WIDTH_MIN, WIDTH_MAX);
        }
        self
    }

    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn opacity_of(&self, device: &str) -> u8 {
        self.opacities.get(device).copied().unwrap_or(self.opacity)
    }

    /// Only the window of `device`; the others stay as they are.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn set_opacity(&mut self, device: &str, opacity: u8) {
        self.opacities.insert(device.to_string(), opacity);
    }

    /// Changes the windows of `devices` by a turn of the knob. False when nothing changed.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn turn_opacity(&mut self, devices: &[String], turn: Glide) -> bool {
        let mut changed = false;
        for device in devices {
            let before = self.opacity_of(device);
            let opacity = opacity_after(device, before, turn);
            if opacity != before {
                self.set_opacity(device, opacity);
                changed = true;
            }
        }
        changed
    }

    /// The chosen devices in the order of `known`, or the first one when none of them is there.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn shown(&self, known: &[Device]) -> Vec<String> {
        let chosen: Vec<String> = known
            .iter()
            .filter(|d| self.devices.contains(&d.id))
            .map(|d| d.id.clone())
            .collect();
        if chosen.is_empty() {
            known.first().map(|d| d.id.clone()).into_iter().collect()
        } else {
            chosen
        }
    }

    /// Each of `known` with whether its window is out.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn states(&self, known: &[Device]) -> Vec<(Device, bool)> {
        let shown = if self.on { self.shown(known) } else { vec![] };
        known
            .iter()
            .map(|d| (d.clone(), shown.contains(&d.id)))
            .collect()
    }

    /// Shows or hides the window of `id`. Hiding the last one turns the cheat sheet off and keeps
    /// the choice for the next time.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn toggle_device(&mut self, id: &str, known: &[Device]) {
        let mut shown = self.shown(known);
        if shown == [id] {
            self.on = false;
        } else if shown.iter().any(|d| d == id) {
            shown.retain(|d| d != id);
        } else {
            shown.push(id.to_string());
        }
        self.devices = shown;
    }

    /// Shows or hides the window of `id`; from hidden, only that one comes up.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn set_device(&mut self, id: &str, on: bool, known: &[Device]) {
        if !self.on {
            if on {
                self.devices = vec![id.to_string()];
                self.on = true;
            }
        } else if self.shown(known).iter().any(|d| d == id) != on {
            self.toggle_device(id, known);
        }
    }

    /// The saved place of another device of `shown`. Its picture may come after the one of `id`.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn place_of_another(&self, id: &str, shown: &[String]) -> Option<Place> {
        shown
            .iter()
            .filter(|d| *d != id)
            .find_map(|d| self.places.get(d).copied())
    }

    /// Gives the place from when there was one window to the device that was in it.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn adopt_old_place(&mut self, known: &[Device]) {
        let Some(device) = self.shown(known).into_iter().next() else {
            return;
        };
        let old = std::mem::take(&mut self.old_place);
        if let (Some(x), Some(top)) = (old.x, old.top)
            && x.is_finite()
            && top.is_finite()
        {
            let width = old.width.filter(|w| w.is_finite()).unwrap_or(WIDTH_FIRST);
            self.places.entry(device).or_insert(Place {
                x,
                top,
                width: width.clamp(WIDTH_MIN, WIDTH_MAX),
            });
        }
    }
}

/// Left edge of a window of `width` next to another one, inside the screen: on its right if there
/// is room, or else on its left.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn beside(other: (f64, f64), width: f64, screen: (f64, f64)) -> Option<f64> {
    const GAP: f64 = 16.0;
    let right = other.1 + GAP;
    let left = other.0 - GAP - width;
    if right + width <= screen.1 {
        Some(right)
    } else if left >= screen.0 {
        Some(left)
    } else {
        None
    }
}

/// Height for a width of 1, for a window whose picture is not there yet.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const HEIGHT_GUESS: f64 = 0.6;

/// Width of a window that was never resized.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const WIDTH_FIRST: f64 = 520.0;
/// The smallest and the largest width, for a picture `height` times as high as it is wide. A square
/// device has fewer and larger buttons than a wide one.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn width_limits(height: f64) -> (f64, f64) {
    if height > 0.8 {
        (200.0, 800.0)
    } else {
        (400.0, 1200.0)
    }
}
/// What is kept, for any device. Windows keeps the width in the dots of the screen, up to five of
/// them for one here.
const WIDTH_MIN: f64 = 200.0;
const WIDTH_MAX: f64 = if cfg!(target_os = "windows") {
    1200.0 * 5.0
} else {
    1200.0
};

/// Base side of the bottom-right resize corner at scale 1.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const CORNER_MAC: f64 = 28.0;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const CORNER_WIN: f64 = 24.0;
/// Side of the bottom-right resize corner as a fraction of the sheet width.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const CORNER_WIDTH_RATIO: f64 = 0.04;
/// Distance from the bottom-right corner where the rounded body starts on the diagonal, as a
/// fraction of the sheet width: `(2 + 55 * (1 - 1/sqrt(2))) / 973`.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const GRIP_INSET_RATIO: f64 = 0.0186;
/// Diagonal reach of the 3-line resize grip at scale 1, kept just outside the body on large widths.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const GRIP_INSET_BASE: f64 = 11.94;
/// Distance of each of the 3 resize grip lines from the bottom-right corner at scale 1.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const GRIP_OFFSETS: [f64; 3] = [6.0, 12.0, 18.0];
/// Inset of each grip line endpoint from the bottom-right edges at scale 1.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const GRIP_END_MARGIN: f64 = 3.0;
/// Stroke width of the 3 resize grip lines at scale 1.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const GRIP_LINE_WIDTH: f64 = 2.0;
/// Minimal non-zero alpha painted into the macOS grip hit region while hovering so the transparent
/// window receives clicks without being visible.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAC_GRIP_HIT_ALPHA: f64 = 0.01;

/// Side of the square bottom-right resize zone, in screen pixels on Windows or points on macOS.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn corner_size(width: f64, base: f64, scale: f64) -> f64 {
    (base * scale).max(width * CORNER_WIDTH_RATIO)
}

/// How far the resize grip is shifted toward the top-left from the bottom-right corner.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn grip_inset(width: f64, scale: f64) -> f64 {
    (width * GRIP_INSET_RATIO - GRIP_INSET_BASE * scale).max(0.0)
}

/// Distance band `(min, max)` from both the right and bottom edges where transparent pixels are
/// filled lightly while the grip is visible so clicks do not fall through between or around lines.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn grip_hit_band(width: f64, base: f64, scale: f64) -> Option<(f64, f64)> {
    let inset = grip_inset(width, scale);
    let corner = corner_size(width, base, scale);
    (corner > inset).then_some((inset, corner))
}

/// Whether a point at `(from_right, from_bottom)` from the bottom-right corner falls inside the
/// light hit-fill region while the grip is shown.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn in_grip_hit_band(from_right: f64, from_bottom: f64, width: f64, base: f64, scale: f64) -> bool {
    grip_hit_band(width, base, scale).is_some_and(|(inset, corner)| {
        from_right >= inset && from_bottom >= inset && from_right <= corner && from_bottom <= corner
    })
}

/// Smallest 8-bit pixel alpha that stays non-zero after multiplying by the layered-window constant
/// alpha for `opacity` (percent).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn min_hit_alpha(opacity: u8) -> u8 {
    let clamped = u16::from(opacity.clamp(OPACITY_MIN, OPACITY_MAX));
    let source_alpha = (clamped * 255 + 50) / 100;
    255u16.div_ceil(source_alpha.max(1)) as u8
}

/// What the MASTER knob sets on the cheat sheets, from 0 on the left to 1 on the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Levelled {
    /// The width of that of the FM-1, whose knob it is. Of one that is not out nothing changes.
    Size,
    /// Never less than `OPACITY_MIN`: a sheet that is out can always be seen.
    Opacity,
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn opacity_after(device: &str, now: u8, turn: Glide) -> u8 {
    let (min, max) = (f64::from(OPACITY_MIN), f64::from(OPACITY_MAX));
    let at = |level: f64| min + (max - min) * level;
    level_after(&format!("opacity {device}"), f64::from(now), turn, at).round() as u8
}

/// What `now` becomes with a turn of the knob. `at`: the value for a level from 0 to 1. `what` names
/// it: the exact level is kept, as what is shown is rounded and a slow turn would be lost in that.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn level_after(what: &str, now: f64, turn: Glide, at: impl Fn(f64) -> f64) -> f64 {
    static EXACT: Mutex<BTreeMap<String, f64>> = Mutex::new(BTreeMap::new());
    let mut exact = EXACT.lock().unwrap_or_else(|p| p.into_inner());
    let (least, most) = (at(0.0), at(1.0));
    let read = if most > least {
        (now - least) / (most - least)
    } else {
        0.0
    };
    // Not when it was set elsewhere since.
    let kept = exact
        .get(what)
        .filter(|level| (at(**level) - now).abs() < 1.0);
    let level = turn.on(kept.copied().unwrap_or(read));
    exact.insert(what.to_string(), level);
    at(level)
}

/// The one of the menu that is nearest to `opacity`: the knob also sets those in between.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn opacity_in_menu(opacity: u8) -> u8 {
    ((opacity.min(OPACITY_MAX) + 5) / 10 * 10).max(OPACITY_MIN)
}

/// The width for `level` of a picture `height` times as high as it is wide, in a room that is
/// (width, height). `scale`: the dots for one here.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn width_at(level: f64, height: f64, scale: f64, room: (f64, f64)) -> f64 {
    let (min, max) = width_limits(height);
    let (min, max) = (min * scale, max * scale);
    let fits = room.0.min(room.1 / height).max(min);
    min + (max.min(fits) - min) * level.clamp(0.0, 1.0)
}

/// This near to the end of the room, a sheet was put against it.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const AGAINST: f64 = 16.0;

/// Where a side of `size` begins that was put at `from`, within `room`, all along one axis as
/// (beginning, end). It grows from its beginning, as when it is dragged, or from its end when that
/// was put against the end of the room. It does not leave the room any further than it was put.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn grown(from: (f64, f64), size: f64, room: (f64, f64), against: f64) -> f64 {
    let from_end = from.1 >= room.1 - against && from.0 > room.0 + against;
    let begin = if from_end { from.1 - size } else { from.0 };
    let room = (room.0.min(from.0), room.1.max(from.1));
    begin.min(room.1 - size).max(room.0)
}

/// Where a sheet or its room is, as ((left, right), (top, bottom)), with larger numbers further down.
type Sides = ((f64, f64), (f64, f64));

/// Where each sheet was put by hand, and where the knob has left it since. Every size is laid out
/// from the first: pushed in from an edge or not, it is back in its place at the size it had.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
#[derive(Default)]
struct Resizing(std::cell::RefCell<std::collections::HashMap<String, (Sides, Sides)>>);

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
impl Resizing {
    /// The left and the top of the sheet at `now` when it gets `size` (width, height).
    fn grow(
        &self,
        device: &str,
        now: Sides,
        size: (f64, f64),
        room: Sides,
        against: f64,
    ) -> (f64, f64) {
        let same =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 2.0 && (a.1 - b.1).abs() < 2.0;
        let mut sheets = self.0.borrow_mut();
        let put = match sheets.get(device) {
            Some((put, left)) if same(left.0, now.0) && same(left.1, now.1) => *put,
            // Moved since, or never turned before.
            _ => now,
        };
        let x = grown(put.0, size.0, room.0, against);
        let y = grown(put.1, size.1, room.1, against);
        let left = ((x, x + size.0), (y, y + size.1));
        sheets.insert(device.to_string(), (put, left));
        (x, y)
    }
}

/// The FM-1s among the devices.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn fm1_ids(shared: &Shared) -> Vec<String> {
    let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
    let devices = rt.config.devices.iter();
    devices
        .filter(|d| d.layout == "fm1")
        .map(|d| d.id.clone())
        .collect()
}

/// Whether the knob set something that is not in the file yet.
#[cfg(any(target_os = "macos", target_os = "windows"))]
static UNSAVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the file is being replaced from outside: what the knob sets stays in memory.
#[cfg(any(target_os = "macos", target_os = "windows"))]
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Saves with `save` once nothing was set for a moment: a knob sets something many times a second.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn save_after_turn(save: fn()) {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    static TURNS: AtomicU64 = AtomicU64::new(0);
    static WAITING: AtomicBool = AtomicBool::new(false);
    UNSAVED.store(true, Ordering::SeqCst);
    TURNS.fetch_add(1, Ordering::SeqCst);
    if WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = std::thread::Builder::new()
        .name("patty-float-save".into())
        .spawn(move || {
            loop {
                let seen = TURNS.load(Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(500));
                if TURNS.load(Ordering::SeqCst) != seen {
                    continue;
                }
                if UNSAVED.load(Ordering::SeqCst) {
                    save();
                }
                WAITING.store(false, Ordering::SeqCst);
                // Turned again just before that: its call did not start another thread.
                if TURNS.load(Ordering::SeqCst) == seen || WAITING.swap(true, Ordering::SeqCst) {
                    return;
                }
            }
        });
    if let Err(e) = started {
        WAITING.store(false, Ordering::SeqCst);
        eprintln!("Patty: could not start saving the cheat sheet: {e}");
        save();
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// An assigned control in the picture: its binding key and place, as fractions of the picture
/// from the top left (`r`, the corner radius, of its width).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct Hit {
    pub key: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub r: f64,
    /// For a control with a long press, which half of it this is; `h` is of the half.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half: Option<Half>,
    /// The control is dark: it is lit up instead of darkened.
    #[serde(default)]
    pub light: bool,
    /// It lies over a knob, and not over its title.
    #[serde(default, rename = "overKnob")]
    pub over_knob: bool,
}

/// The top half runs the short press, the bottom one the long press.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Half {
    Top,
    Bottom,
}

/// Where the screen of the device is in the picture, in the same fractions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Where the screen is in the pictures of an FM-1 that were kept without it, all drawn alike up to 1.2.0.
/// Only the main window draws them anew, and it may stay closed.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const OLD_FM1_SCREEN: Area = Area {
    x: 287.0 / 973.0,
    y: 85.0 / 618.0,
    w: 154.0 / 973.0,
    h: 154.0 / 618.0,
};

/// Adds the place of the screen to the pictures of an earlier version.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn place_old_screens(
    devices: &[crate::config::Instance],
    images: &mut std::collections::HashMap<(String, String), crate::float_cache::Image>,
) {
    for ((device, _), image) in images {
        if image.screen.is_none() && devices.iter().any(|d| d.id == *device && d.layout == "fm1") {
            image.screen = Some(OLD_FM1_SCREEN);
        }
    }
}

/// The buttons 1, 2 and 3 of the presets, as version 1.2.0 noted them beside its pictures.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn is_preset_mark(hit: &Hit) -> bool {
    hit.key
        .split_once('/')
        .is_some_and(|(_, control)| control.starts_with("set:"))
}

/// Takes the 1, 2 and 3 of version 1.2.0 out of its pictures, and says which ones it changed. The picture itself
/// stays: only the main window draws it anew, and it may stay closed.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn erase_preset_marks(
    images: &mut std::collections::HashMap<(String, String), crate::float_cache::Image>,
) -> Vec<(String, String)> {
    let mut changed = Vec::new();
    for (key, image) in images {
        let marks: Vec<Hit> = (image.hits.iter().filter(|h| is_preset_mark(h)))
            .cloned()
            .collect();
        if marks.is_empty() {
            continue;
        }
        match without_marks(&image.png, &marks) {
            Ok(png) => {
                image.png = png;
                image.hits.retain(|h| !is_preset_mark(h));
                changed.push(key.clone());
            }
            Err(e) => crate::diag_log(&format!("float-cache {key:?}: {e}")),
        }
    }
    changed
}

/// `png` with the row of `marks` filled with the body beside it. Nothing else is drawn in that strip.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn without_marks(png: &[u8], marks: &[Hit]) -> Result<Vec<u8>, String> {
    use image::{ImageFormat::Png, load_from_memory_with_format};
    let mut picture = load_from_memory_with_format(png, Png)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    let edge = |of: fn(&Hit) -> f64, pick: fn(f64, f64) -> f64| marks.iter().map(of).reduce(pick);
    let (Some(left), Some(top), Some(right), Some(bottom)) = (
        edge(|h| h.x, f64::min),
        edge(|h| h.y + h.h / 5.0, f64::min),
        edge(|h| h.x + h.w, f64::max),
        edge(|h| h.y + h.h * 4.0 / 5.0, f64::max),
    ) else {
        return Err("no marks".into());
    };
    // A mark can be pressed a third of its height above and below it. One dot more on each side, for the soft edges.
    let dot = |v: f64, size: u32| (v * f64::from(size)).clamp(0.0, f64::from(size));
    let (left, right) = (
        (dot(left, width).floor() as u32).saturating_sub(1),
        (dot(right, width).ceil() as u32 + 1).min(width),
    );
    let (top, bottom) = (
        (dot(top, height).floor() as u32).saturating_sub(1),
        (dot(bottom, height).ceil() as u32 + 1).min(height),
    );
    let beside = left.checked_sub(1).ok_or("the marks are at the edge")?;
    for y in top..bottom {
        let body = *picture.get_pixel(beside, y);
        for x in left..right {
            picture.put_pixel(x, y, body);
        }
    }
    let mut out = Vec::new();
    picture
        .write_to(&mut std::io::Cursor::new(&mut out), Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Leaves only pictures of the preset that is used. Version 1.2.0 kept one for each, that of the first
/// preset under the name of the profile, and another one may be used now.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn keep_sets_in_use(
    config: &Config,
    images: &mut std::collections::HashMap<(String, String), crate::float_cache::Image>,
) {
    for profile in &config.profiles {
        for device in &config.devices {
            let preset = profile.preset(&device.id);
            let used = crate::config::key_in(preset, &device.id);
            let fits =
                |i: &crate::float_cache::Image| i.drawn_as.as_ref().is_none_or(|d| *d == used);
            let key = (device.id.clone(), profile.id.clone());
            // Also when there is none under that name: the right one may be there under its own.
            if images.get(&key).is_some_and(fits) {
                continue;
            }
            images.remove(&key);
            let kept = (
                device.id.clone(),
                crate::config::key_in(preset, &profile.id),
            );
            if let Some(image) = images.get(&kept).filter(|i| fits(i)).cloned() {
                images.insert(key, image);
            }
        }
    }
}

/// Some pictures may be gone since they were numbered: a number must not be given twice.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn last_generation(
    images: &std::collections::HashMap<(String, String), crate::float_cache::Image>,
) -> u64 {
    images.values().map(|i| i.generation).max().unwrap_or(0)
}

/// The control `hit` where another picture has it, with the hits `new`: its shade is drawn there. What it runs stays, for
/// when it is let go of. Out of the picture when it is not there any more.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn moved_with(hit: &Hit, new: &[Hit]) -> Hit {
    let far = |h: &Hit| (h.x - hit.x).hypot(h.y - hit.y);
    // The title and the side of a knob run the same.
    let now = (new.iter())
        .filter(|h| h.key == hit.key && h.half == hit.half)
        .min_by(|a, b| far(a).total_cmp(&far(b)));
    now.cloned().unwrap_or_else(|| Hit {
        x: -1.0,
        y: -1.0,
        w: 0.0,
        h: 0.0,
        r: 0.0,
        ..hit.clone()
    })
}

/// How strongly a control is shaded while it is pressed, and while the pointer is over it.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const SHADE_PRESSED: f64 = 0.32;
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const SHADE_OVER: f64 = 0.14;
/// How much stronger the shade over a knob on a dark body is: the knob is dark as well, and it would hardly show. That over a
/// title stays, or the white letters would be lost in it.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const SHADE_KNOB: f64 = 1.4;
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn shade_of(hit: &Hit, alpha: f64) -> f64 {
    if hit.light && hit.over_knob {
        alpha * SHADE_KNOB
    } else {
        alpha
    }
}
/// How long it stays shaded after it is let go of, or a quick click would not show.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const SHADE_AFTER_MS: u32 = 200;

/// How far the pointer goes, in points, before a press on a knob is a move of the window.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const KNOB_SLACK: f64 = 4.0;

/// Whether a press on a knob that has come this far moves the window instead of turning the knob.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn moves_window(dx: f64, dy: f64, slack: f64) -> bool {
    dx.hypot(dy) >= slack
}

/// What the picture in a window is: the name of its sheet, and `Image::drawn_as`.
#[cfg(any(target_os = "macos", target_os = "windows"))]
type Drawn = (String, Option<String>);

impl Hit {
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn is_long(&self) -> bool {
        self.half == Some(Half::Bottom)
    }

    /// A knob turns when it is let go of, so that the window can be moved by it. Nothing is held on a
    /// knob, so nothing is late for it.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn turns_knob(&self) -> bool {
        self.key.ends_with(":cw") || self.key.ends_with(":ccw")
    }

    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn contains(&self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

/// Use the selected profile, even if it has no bindings. Without one, prefer a filled sheet.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn opening_profile(
    config: &Config,
    wanted: Option<&str>,
    last: &str,
    devices: &[String],
) -> String {
    if let Some(profile) = wanted.and_then(|id| config.profile(id)) {
        return profile.id.clone();
    }
    let has_assignments = |id: &str| {
        config.profile(id).is_some_and(|profile| {
            profile.bindings.iter().any(|(key, b)| {
                let (key, preset) = split_preset(key);
                let owner = device_of(key);
                !b.is_empty()
                    && preset == profile.preset(owner)
                    && devices.iter().any(|d| d == owner)
            })
        })
    };
    std::iter::once(last)
        .chain(config.profiles.iter().map(|p| p.id.as_str()))
        .find(|id| has_assignments(id))
        .unwrap_or(COMMON_PROFILE)
        .to_string()
}

/// The profile shown after switching to the app `front`: its own one, or the common one.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn front_profile(config: &Config, front: &str) -> String {
    config
        .profile_for_app(front)
        .map_or_else(|| COMMON_PROFILE.to_string(), |p| p.id.clone())
}

/// Whether every one of `devices` has its picture for `profile`.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn all_drawn<T>(
    images: &std::collections::HashMap<(String, String), T>,
    devices: &[String],
    profile: &str,
) -> bool {
    devices
        .iter()
        .all(|d| images.contains_key(&(d.clone(), profile.to_string())))
}

/// What the page and the tray show.
#[derive(Clone, Debug, Serialize)]
pub struct View {
    pub on: bool,
    /// The chosen devices as saved; the page applies the same rule as `Settings::shown`.
    pub devices: Vec<String>,
}

impl From<&Settings> for View {
    fn from(s: &Settings) -> Self {
        View {
            on: s.on,
            devices: s.devices.clone(),
        }
    }
}

/// Whether the screen of the FM-1 shows the app in front (lcd.rs): then the app in front is heard here too, with or
/// without a sheet, and lcd.rs is told when it changes.
static LCD_FRONT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn lcd_hears_front() -> bool {
    LCD_FRONT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn hear_front_for_lcd(app: &tauri::AppHandle, on: bool) {
    if LCD_FRONT.swap(on, std::sync::atomic::Ordering::Relaxed) == on {
        return;
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    if let Err(e) = app.run_on_main_thread(imp::rewatch) {
        eprintln!("Patty: could not follow the app in front for the screen: {e}");
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = app;
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use imp::{
    devices, flush, has_picture, hold_saves, init, raise_with_main, resume_saves, screen_changed,
    set_by_level, set_device, set_devices, set_image, show_open_profile, view,
};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::{
    devices, flush, has_picture, hold_saves, init, raise_with_main, resume_saves, screen_changed,
    set_by_level, set_device, set_devices, set_image, show_open_profile, view,
};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod stub {
    use super::*;

    const UNSUPPORTED: &str = "チートシートの表示は、今のところMacだけで使用できます";

    pub fn init(_app: &tauri::AppHandle, _shared: &Arc<Shared>, _dir: &std::path::Path) {}
    pub fn view() -> Option<View> {
        None
    }
    pub fn devices() -> Vec<(Device, bool)> {
        vec![]
    }
    pub fn has_picture(_id: &str) -> bool {
        false
    }
    pub fn flush() -> bool {
        true
    }
    pub fn hold_saves() -> bool {
        true
    }
    pub fn resume_saves() {}
    pub fn set_by_level(_what: Levelled, _turn: Glide) -> Result<(), String> {
        Err(t(UNSUPPORTED).into())
    }
    pub fn set_device(_id: &str, _on: bool, _profile: Option<String>) -> Result<(), String> {
        Err(t(UNSUPPORTED).into())
    }
    pub fn screen_changed() {}
    pub fn raise_with_main(_main: tauri::Window) {}
    pub fn set_devices(_devices: Vec<Device>, _profiles: Vec<String>) -> Result<(), String> {
        Err(t(UNSUPPORTED).into())
    }
    pub fn show_open_profile(_profile: String) -> Result<(), String> {
        Err(t(UNSUPPORTED).into())
    }
    pub fn set_image(
        _device: String,
        _profile: String,
        _png: Vec<u8>,
        _hits: Vec<Hit>,
        _screen: Option<Area>,
        _drawn_as: Option<String>,
    ) -> Result<(), String> {
        Err(t(UNSUPPORTED).into())
    }
}

/// Whether what is typed now goes to a window of Patty. Its memo does not count: it is used next to another app,
/// and a button may paste into it or close it. On macOS Patty stays in front after its last window was closed:
/// the buttons work again then.
pub fn patty_in_front(app: &tauri::AppHandle) -> bool {
    #[cfg(target_os = "macos")]
    let own = imp::patty_is_in_front();
    #[cfg(target_os = "windows")]
    let own = imp::foreground_is_own_process();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let own = false;
    own && !crate::memo::is_in_front() && has_open_window(app)
}

/// Whether the settings are what the user is at: a window of Patty is in front, or the memo that was opened from it.
/// What runs then is what the page shows. `memo`: `memo::is_in_front()`.
pub fn page_in_use(app: &tauri::AppHandle, memo: bool) -> bool {
    if !memo {
        return patty_in_front(app);
    }
    #[cfg(target_os = "macos")]
    let own = imp::patty_is_in_front();
    #[cfg(target_os = "windows")]
    let own = crate::memo::is_beside_patty();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let own = false;
    own && has_open_window(app)
}

/// How long the main thread has to answer. It can be waiting for the thread that asks, so not for good.
const WINDOWS_ANSWER: std::time::Duration = std::time::Duration::from_millis(100);

/// Whether one of the windows made by Tauri can be seen: the main one, the WIP image or the settings of the display.
/// The cheat sheets and the memo are not among them. True without an answer: then a button runs nothing.
fn has_open_window(app: &tauri::AppHandle) -> bool {
    use tauri::Manager;
    let (tell, told) = std::sync::mpsc::channel();
    let handle = app.clone();
    let asked = app.run_on_main_thread(move || {
        let open = handle
            .webview_windows()
            .values()
            .any(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
        let _ = tell.send(open);
    });
    asked.is_err() || told.recv_timeout(WINDOWS_ANSWER).unwrap_or(true)
}

/// Whether the left button of the mouse (or the tip of the pen) is down now.
#[cfg(target_os = "macos")]
pub fn mouse_button_down() -> bool {
    objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0
}

#[cfg(target_os = "windows")]
pub fn mouse_button_down() -> bool {
    imp::primary_mouse_button_down()
}

/// The cheat sheet cannot be pressed here yet.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn mouse_button_down() -> bool {
    false
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{MutexGuard, OnceLock, Weak};
    use std::time::Duration;

    use core_graphics::event::EventField;
    use objc2::rc::Retained;
    use objc2::{
        AllocAnyThread, DefinedClass, Encoding, MainThreadMarker, MainThreadOnly, RefEncode,
        define_class, msg_send, sel,
    };
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSBackingStoreType, NSBezierPath, NSColor,
        NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSImage, NSImageScaling,
        NSImageView, NSLineCapStyle, NSMenu, NSMenuItem, NSNormalWindowLevel, NSPanel, NSScreen,
        NSStatusWindowLevel, NSTrackingArea, NSTrackingAreaOptions, NSView,
        NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
        NSWorkspaceDidActivateApplicationNotification,
    };
    use objc2_foundation::{
        NSData, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    };
    use tauri::AppHandle;

    use crate::float_cache::{self, Image};
    use crate::lcd::draw::Canvas;

    struct Inner {
        settings: Settings,
        devices: Vec<Device>,
        images: HashMap<(String, String), Image>,
        generation: u64,
        profile: String,
        /// Just turned on, and no other app has come to the front since.
        opening: bool,
        /// The profile open on the page when it was turned on there.
        wanted: Option<String>,
        /// The profile open on the page in front, until all its pictures are here.
        next: Option<String>,
        /// Counts what the page asked for, so that an app that was in front before it does not take over.
        page_asked: u64,
    }

    impl Inner {
        /// The picture of this device.
        fn picture(&self, device: &str) -> (String, String) {
            (device.to_string(), self.profile.clone())
        }

        fn shown_devices(&self) -> Vec<String> {
            self.settings.shown(&self.devices)
        }

        /// Changes to `next` once every sheet has its picture: a sheet without one would close.
        fn show_next(&mut self) {
            let ready = |id: &String| {
                !self.settings.on || all_drawn(&self.images, &self.shown_devices(), id)
            };
            if self.next.as_ref().is_some_and(ready)
                && let Some(id) = self.next.take()
            {
                self.opening = false;
                self.profile = id;
            }
        }
    }

    struct Ctx {
        app: AppHandle,
        shared: Weak<Shared>,
        path: PathBuf,
        inner: Mutex<Inner>,
    }

    static CTX: OnceLock<Ctx> = OnceLock::new();

    /// The window of one device.
    struct Ui {
        device: String,
        panel: Retained<NSPanel>,
        picture: Retained<NSImageView>,
        grip: Retained<GripView>,
        shown: Option<u64>,
        ratio: f64,
    }

    thread_local! {
        static UI: RefCell<Vec<Ui>> = const { RefCell::new(Vec::new()) };
        static FRONT_WATCHER: RefCell<Option<Retained<FrontWatcher>>> = const { RefCell::new(None) };
        /// Whether a sheet is shown, and so follows the app in front.
        static SHEETS: Cell<bool> = const { Cell::new(false) };
        static RESIZING: super::Resizing = super::Resizing::default();
    }

    /// Hears the app in front while a sheet or the screen of the FM-1 wants it.
    pub fn rewatch() {
        if let Some(mtm) = MainThreadMarker::new() {
            watch_front(SHEETS.get() || super::lcd_hears_front(), mtm);
        }
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this type has no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "PattyFloatFrontWatcher"]
        struct FrontWatcher;

        unsafe impl NSObjectProtocol for FrontWatcher {}

        impl FrontWatcher {
            #[unsafe(method(frontChanged:))]
            fn front_changed(&self, _note: &NSNotification) {
                if SHEETS.get() {
                    // Longer than the cache of `frontmost_app`, so the new app is seen.
                    follow_front_app(Duration::from_millis(180));
                }
                if super::lcd_hears_front() {
                    crate::lcd::front_changed();
                }
            }
        }
    );

    /// Follow the front app even while every sheet is waiting for its picture.
    fn watch_front(watch: bool, mtm: MainThreadMarker) {
        FRONT_WATCHER.with_borrow_mut(|slot| {
            if watch && slot.is_none() {
                // SAFETY: the selector is defined above and takes this notification.
                unsafe {
                    let watcher: Retained<FrontWatcher> = msg_send![FrontWatcher::alloc(mtm), init];
                    NSWorkspace::sharedWorkspace()
                        .notificationCenter()
                        .addObserver_selector_name_object(
                            &watcher,
                            sel!(frontChanged:),
                            Some(NSWorkspaceDidActivateApplicationNotification),
                            None,
                        );
                    *slot = Some(watcher);
                }
            } else if !watch && let Some(watcher) = slot.take() {
                // SAFETY: this observer was registered on the same center.
                unsafe {
                    NSWorkspace::sharedWorkspace()
                        .notificationCenter()
                        .removeObserver(&watcher);
                }
            }
        });
    }

    fn ctx() -> Result<&'static Ctx, String> {
        CTX.get()
            .ok_or_else(|| t("チートシートの準備ができていません").into())
    }

    fn lock(c: &Ctx) -> MutexGuard<'_, Inner> {
        c.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn init(app: &AppHandle, shared: &Arc<Shared>, dir: &std::path::Path) {
        let path = dir.join("float.json");
        let (mut devices, mut images) = float_cache::load(&dir.join("float-cache"));
        {
            let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
            super::place_old_screens(&rt.config.devices, &mut images);
            super::keep_sets_in_use(&rt.config, &mut images);
        }
        // Once: the main window may not draw them for long.
        for key in super::erase_preset_marks(&mut images) {
            float_cache::save(&dir.join("float-cache"), &key, &images[&key]);
        }
        if devices.is_empty() {
            devices = super::config_devices(shared);
        }
        let (settings, unread) = Settings::load(&path);
        *super::SAVING.lock().unwrap_or_else(|p| p.into_inner()) = unread;
        let _ = CTX.set(Ctx {
            app: app.clone(),
            shared: Arc::downgrade(shared),
            path,
            inner: Mutex::new(Inner {
                settings,
                devices,
                generation: super::last_generation(&images),
                images,
                profile: COMMON_PROFILE.into(),
                opening: false,
                wanted: None,
                next: None,
                page_asked: 0,
            }),
        });
        open_sheet(None);
    }

    pub fn view() -> Option<View> {
        let c = CTX.get()?;
        let s = &lock(c).settings;
        Some(s.into())
    }

    /// Whether there is anything to show for `id` in the profile that is up.
    pub fn has_picture(id: &str) -> bool {
        CTX.get().is_some_and(|c| {
            let inner = lock(c);
            inner.images.contains_key(&inner.picture(id))
        })
    }

    /// Every device, and whether its cheat sheet is out.
    pub fn devices() -> Vec<(Device, bool)> {
        let Some(c) = CTX.get() else { return vec![] };
        let inner = lock(c);
        inner.settings.states(&inner.devices)
    }

    /// Changes the settings and saves them. None when nothing changed.
    fn store(c: &Ctx, f: impl FnOnce(&mut Settings)) -> Option<Settings> {
        let mut unread = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
        let (next, raw) = {
            let mut inner = lock(c);
            let mut next = inner.settings.clone();
            f(&mut next);
            let next = next.sanitized();
            if next == inner.settings {
                return None;
            }
            inner.settings = next.clone();
            // While the settings are locked: what the knob sets after this counts again.
            super::UNSAVED.store(false, Ordering::SeqCst);
            let raw = serde_json::to_vec_pretty(&next);
            (next, raw)
        };
        if super::HELD.load(Ordering::SeqCst) {
            super::UNSAVED.store(true, Ordering::SeqCst);
            return Some(next);
        }
        let saved = raw.map_err(|e| e.to_string()).and_then(|raw| {
            crate::memo::keep_unread(&c.path, &mut unread)?;
            crate::write_atomic(&c.path, &raw)
        });
        if let Err(e) = saved {
            super::UNSAVED.store(true, Ordering::SeqCst);
            eprintln!("Patty: could not save float.json: {e}");
        }
        Some(next)
    }

    /// Writes the settings as they are now, with `SAVING` locked by the caller. False when they could not be written.
    fn write(c: &Ctx, unread: &mut bool) -> bool {
        // Before they are read: what the knob sets after this counts again.
        super::UNSAVED.store(false, Ordering::SeqCst);
        let raw = serde_json::to_vec_pretty(&lock(c).settings);
        let saved = raw.map_err(|e| e.to_string()).and_then(|raw| {
            crate::memo::keep_unread(&c.path, unread)?;
            crate::write_atomic(&c.path, &raw)
        });
        if let Err(e) = &saved {
            super::UNSAVED.store(true, Ordering::SeqCst);
            eprintln!("Patty: could not save float.json: {e}");
        }
        saved.is_ok()
    }

    /// Saves what `set_by_level` changed, and tells the page.
    fn save_turned() {
        let Some(c) = CTX.get() else { return };
        {
            let mut unread = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
            if super::HELD.load(Ordering::SeqCst) {
                return;
            }
            write(c, &mut unread);
        }
        super::tell(&c.app);
    }

    /// Saves at once what is not in the file yet, and with `hold` keeps the file as it is from then on. One that is just
    /// being written is done first.
    fn write_unsaved(hold: bool) -> bool {
        let Some(c) = CTX.get() else { return true };
        let mut unread = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
        if super::UNSAVED.load(Ordering::SeqCst)
            && (super::HELD.load(Ordering::SeqCst) || !write(c, &mut unread))
        {
            return false;
        }
        if hold {
            super::HELD.store(true, Ordering::SeqCst);
        }
        true
    }

    /// Before the file is read, and at the end. False when something could not be saved.
    pub fn flush() -> bool {
        write_unsaved(false)
    }

    /// Before the file is replaced: saves the same, and nothing after it. False when that failed and nothing is held.
    pub fn hold_saves() -> bool {
        write_unsaved(true)
    }

    /// The file was not replaced after all: saves what changed meanwhile.
    pub fn resume_saves() {
        {
            let _saving = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
            super::HELD.store(false, Ordering::SeqCst);
        }
        flush();
    }

    /// Notes a change of the settings before they are unlocked, so that a save that comes right after it is not left out.
    fn counts(changed: bool) -> bool {
        if changed {
            super::UNSAVED.store(true, Ordering::SeqCst);
        }
        changed
    }

    /// Sets it for the MASTER knob: at once on the screen, and in the file when the knob is still.
    pub fn set_by_level(what: super::Levelled, turn: Glide) -> Result<(), String> {
        /// What is not on the screen yet; a slow screen takes several turns as one.
        static NEXT: Mutex<crate::master::Waiting<super::Levelled>> = Mutex::new(None);
        let next = || NEXT.lock().unwrap_or_else(|p| p.into_inner());
        let c = ctx()?;
        if crate::master::put_after(&mut next(), what, turn) {
            return Ok(());
        }
        let queued = c.app.run_on_main_thread(move || {
            let Some((what, turns)) = NEXT.lock().unwrap_or_else(|p| p.into_inner()).take() else {
                return;
            };
            for turn in turns {
                let changed = match what {
                    super::Levelled::Opacity => {
                        let ids = c.shared.upgrade().map(|s| super::fm1_ids(&s));
                        let ids = ids.unwrap_or_default();
                        let mut inner = lock(c);
                        counts(inner.settings.turn_opacity(&ids, turn))
                    }
                    super::Levelled::Size => resize_on_main(c, turn),
                };
                if changed {
                    refresh_on_main(c);
                    super::save_after_turn(save_turned);
                }
            }
        });
        queued.map_err(|e| {
            next().take();
            tf!("チートシートを変更できませんでした: {e}"; e = e)
        })
    }

    /// Like `store`, and updates the window, the tray and the page.
    fn change(f: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let c = ctx()?;
        if store(c, f).is_some() {
            super::tell(&c.app);
            refresh(c);
        }
        Ok(())
    }

    /// Keeps where new windows opened, or they could change places at the next launch.
    fn keep_places(c: &Ctx, opened: Vec<(String, Place)>) {
        if !opened.is_empty() {
            store(c, |s| {
                for (device, place) in opened {
                    s.places.entry(device).or_insert(place);
                }
            });
        }
    }

    /// `profile` is the one open on the page, when it is turned on there.
    pub fn set_on(on: bool, profile: Option<String>) -> Result<(), String> {
        change(|s| s.on = on)?;
        open_sheet(profile);
        Ok(())
    }

    /// The switch of one device on the page. `profile` is the one open there.
    pub fn set_device(id: &str, on: bool, profile: Option<String>) -> Result<(), String> {
        let c = ctx()?;
        let (was_on, known) = {
            let mut inner = lock(c);
            if !inner.settings.on
                && on
                && let Some(profile) = &profile
            {
                // The first refresh can run before the opening worker.
                inner.profile.clone_from(profile);
            }
            (inner.settings.on, inner.devices.clone())
        };
        change(|s| s.set_device(id, on, &known))?;
        if was_on {
            choose_opening();
        } else {
            open_sheet(profile);
        }
        Ok(())
    }

    /// The devices to choose from and the profiles in use; pictures of anything else are dropped.
    pub fn set_devices(devices: Vec<Device>, profiles: Vec<String>) -> Result<(), String> {
        let c = ctx()?;
        // Saved at once: the old form is gone from the file after the first change.
        store(c, |s| s.adopt_old_place(&devices));
        let changed;
        {
            let mut inner = lock(c);
            float_cache::sync(
                &c.path.with_file_name("float-cache"),
                &mut inner.images,
                &devices,
                &profiles,
            );
            changed = inner.devices != devices;
            inner.devices = devices;
            if !inner.opening && !profiles.contains(&inner.profile) {
                inner.profile = COMMON_PROFILE.into();
            }
        }
        if changed {
            super::tell(&c.app);
        }
        refresh(c);
        choose_opening();
        Ok(())
    }

    pub fn set_image(
        device: String,
        profile: String,
        png: Vec<u8>,
        hits: Vec<Hit>,
        screen: Option<Area>,
        drawn_as: Option<String>,
    ) -> Result<(), String> {
        let c = ctx()?;
        {
            let mut inner = lock(c);
            inner.generation += 1;
            let generation = inner.generation;
            let key = (device, profile);
            let image = Image {
                generation,
                png,
                hits,
                screen,
                drawn_as,
            };
            float_cache::save(&c.path.with_file_name("float-cache"), &key, &image);
            inner.images.insert(key, image);
            inner.show_next();
        }
        refresh(c);
        Ok(())
    }

    /// The main window is in front with this profile open: the sheets show what is being edited, until
    /// another app comes to the front. What the device runs is not changed by it.
    pub fn show_open_profile(profile: String) -> Result<(), String> {
        let c = ctx()?;
        {
            let mut inner = lock(c);
            inner.page_asked += 1;
            inner.next = Some(profile);
            inner.show_next();
        }
        refresh(c);
        Ok(())
    }

    /// Starts with the profile selected on the page, if supplied.
    fn open_sheet(wanted: Option<String>) {
        let Some(c) = CTX.get() else { return };
        {
            let mut inner = lock(c);
            inner.opening = inner.settings.on;
            inner.wanted = wanted;
        }
        choose_opening();
    }

    /// Picks the first picture; again when the devices arrive or another one is chosen.
    fn choose_opening() {
        let Some(c) = CTX.get() else { return };
        if !lock(c).opening {
            return;
        }
        spawn("patty-float-open", move || {
            let front = crate::menus::frontmost_app();
            let Some(shared) = c.shared.upgrade() else {
                return;
            };
            let (devices, wanted, last) = {
                let inner = lock(c);
                (
                    inner.shown_devices(),
                    inner.wanted.clone(),
                    inner.profile.clone(),
                )
            };
            let profile = {
                let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
                let own = front
                    .as_deref()
                    .and_then(|name| rt.config.profile_for_app(name))
                    .map(|p| p.id.as_str());
                opening_profile(&rt.config, wanted.as_deref().or(own), &last, &devices)
            };
            {
                let mut inner = lock(c);
                if !inner.opening {
                    return;
                }
                inner.profile = profile;
            }
            refresh(c);
        });
    }

    /// Finds the profile of the app in front the same way a pressed control does, off the main thread.
    /// Patty itself coming to the front changes nothing here; the page tells its profile (`show_open_profile`).
    fn follow_front_app(delay: Duration) {
        let Some(c) = CTX.get() else { return };
        let page_asked = {
            let inner = lock(c);
            if !inner.settings.on {
                return;
            }
            inner.page_asked
        };
        spawn("patty-float-front", move || {
            std::thread::sleep(delay);
            if patty_is_in_front() {
                return;
            }
            let Some(front) = crate::menus::frontmost_app() else {
                return;
            };
            let Some(shared) = c.shared.upgrade() else {
                return;
            };
            let profile = {
                let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
                front_profile(&rt.config, &front)
            };
            {
                let mut inner = lock(c);
                if inner.page_asked != page_asked {
                    return; // the page came to the front meanwhile
                }
                inner.opening = false;
                // Its picture is still being drawn: the sheets stay until then instead of closing.
                if inner.next.as_ref() != Some(&profile) {
                    inner.next = None;
                    inner.profile = profile;
                }
            }
            refresh(c);
        });
    }

    pub fn patty_is_in_front() -> bool {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|app| u32::try_from(app.processIdentifier()) == Ok(std::process::id()))
    }

    fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
        if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
            eprintln!("Patty: could not start {name}: {e}");
        }
    }

    /// The main window came to the front: the two belong together, so this follows right behind.
    pub fn raise_with_main(main: tauri::Window) {
        let Some(c) = CTX.get() else { return };
        let queued = c.app.run_on_main_thread(move || {
            let Ok(main) = main.ns_window() else { return };
            // SAFETY: Tauri returns its live NSWindow, held by `main`, and this is the main thread.
            let Some(main) = (unsafe { main.cast::<objc2_app_kit::NSWindow>().as_ref() }) else {
                return;
            };
            UI.with(|slot| {
                let Ok(open) = slot.try_borrow() else { return };
                for ui in open
                    .iter()
                    .filter(|ui| ui.panel.level() == NSNormalWindowLevel)
                {
                    ui.panel.orderWindow_relativeTo(
                        objc2_app_kit::NSWindowOrderingMode::Below,
                        main.windowNumber(),
                    );
                }
            });
        });
        if let Err(e) = queued {
            eprintln!("Patty: could not raise the cheat sheet: {e}");
        }
    }

    /// The FM-1 shows something else on its screen: only that is drawn again.
    pub fn screen_changed() {
        let Some(c) = CTX.get() else { return };
        let on = |c: &Ctx| {
            let settings = &lock(c).settings;
            settings.on && settings.screen
        };
        if !on(c) {
            return;
        }
        let queued = c.app.run_on_main_thread(move || {
            let on = on(c);
            UI.with_borrow(|open| {
                for ui in open {
                    ui.grip.light(on);
                }
            });
        });
        if let Err(e) = queued {
            eprintln!("Patty: could not show the screen on the cheat sheet: {e}");
        }
    }

    fn refresh(c: &'static Ctx) {
        if let Err(e) = c.app.run_on_main_thread(move || refresh_on_main(c)) {
            eprintln!("Patty: could not update the floating picture: {e}");
        }
    }

    /// Makes the sheets of the FM-1 that are out wider or narrower by a turn of the knob. False when none is.
    fn resize_on_main(c: &Ctx, turn: Glide) -> bool {
        let (Some(shared), Some(mtm)) = (c.shared.upgrade(), MainThreadMarker::new()) else {
            return false;
        };
        let ids = super::fm1_ids(&shared);
        let rooms: Vec<NSRect> = NSScreen::screens(mtm)
            .iter()
            .map(|s| s.visibleFrame())
            .collect();
        // Up is more here.
        let side = |r: &NSRect| {
            (
                (r.origin.x, r.origin.x + r.size.width),
                (-(r.origin.y + r.size.height), -r.origin.y),
            )
        };
        let places: Vec<(String, Place)> = UI.with_borrow(|open| {
            open.iter()
                .filter(|ui| ids.contains(&ui.device) && ui.panel.isVisible())
                .filter(|ui| {
                    // The mouse has it.
                    let d = ui.grip.ivars();
                    !(d.moving.get() || d.held.get())
                })
                .filter_map(|ui| {
                    let now = ui.panel.frame();
                    let room = ui.panel.screen().map(|s| s.visibleFrame());
                    let room = room.or_else(|| rooms.first().copied())?;
                    let size = (room.size.width, room.size.height);
                    let width = super::level_after(&ui.device, now.size.width, turn, |level| {
                        super::width_at(level, 1.0 / ui.ratio, 1.0, size)
                    });
                    let sheet = (width, width / ui.ratio);
                    let (x, top) = RESIZING.with(|r| {
                        r.grow(&ui.device, side(&now), sheet, side(&room), super::AGAINST)
                    });
                    let place = Place {
                        x,
                        top: -top,
                        width,
                    };
                    Some((ui.device.clone(), place))
                })
                .collect()
        });
        keep_resized(c, places)
    }

    /// False when that is where they are already.
    fn keep_resized(c: &Ctx, places: Vec<(String, Place)>) -> bool {
        let mut inner = lock(c);
        let mut changed = false;
        for (device, place) in places {
            changed |= inner.settings.places.insert(device, place) != Some(place);
        }
        counts(changed)
    }

    fn refresh_on_main(c: &'static Ctx) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        /// The picture, its controls and what it is.
        type Drawing = (Vec<u8>, Vec<Hit>, Option<Area>, Drawn);
        struct Sheet {
            device: String,
            generation: u64,
            /// Only when the window does not show it yet.
            new: Option<Drawing>,
        }
        let drawn: HashMap<String, u64> = UI.with_borrow(|open| {
            open.iter()
                .filter_map(|ui| Some((ui.device.clone(), ui.shown?)))
                .collect()
        });
        let (settings, shown, sheets) = {
            let inner = lock(c);
            let sheet = |device: String| {
                let key = inner.picture(&device);
                let ((_, profile), img) = inner.images.get_key_value(&key)?;
                Some(Sheet {
                    new: (drawn.get(&device) != Some(&img.generation)).then(|| {
                        (
                            img.png.clone(),
                            img.hits.clone(),
                            img.screen,
                            (profile.clone(), img.drawn_as.clone()),
                        )
                    }),
                    generation: img.generation,
                    device,
                })
            };
            let devices = if inner.settings.on {
                inner.shown_devices()
            } else {
                Vec::new()
            };
            let sheets: Vec<Sheet> = devices.iter().cloned().filter_map(sheet).collect();
            (inner.settings.clone(), devices, sheets)
        };
        SHEETS.set(!shown.is_empty());
        watch_front(SHEETS.get() || super::lcd_hears_front(), mtm);
        let mut opened = Vec::new();
        UI.with_borrow_mut(|open| {
            open.retain(|ui| {
                let keep = sheets.iter().any(|s| s.device == ui.device);
                if !keep {
                    close(ui);
                }
                keep
            });
            for sheet in sheets {
                let at = open
                    .iter()
                    .position(|ui| ui.device == sheet.device)
                    .unwrap_or_else(|| {
                        open.push(open_panel(mtm, sheet.device.clone()));
                        open.len() - 1
                    });
                if let Some((png, hits, screen, drawn)) = sheet.new {
                    let data = NSData::with_bytes(&png);
                    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
                        eprintln!("Patty: the floating picture could not be read");
                        continue;
                    };
                    let ui = &mut open[at];
                    let size = image.size();
                    if size.width > 0.0 && size.height > 0.0 {
                        ui.ratio = size.width / size.height;
                    }
                    ui.picture.setImage(Some(&image));
                    ui.grip.ivars().hits.replace(hits);
                    ui.grip.ivars().over.replace(None);
                    // What it would turn is not in the picture any more.
                    // The window can still be moved by it.
                    if ui.grip.ivars().waiting.borrow().is_some() {
                        ui.grip.ivars().pressed.replace(None);
                    }
                    let mut pressed = ui.grip.ivars().pressed.borrow_mut();
                    if let Some(hit) = pressed.as_mut() {
                        *hit = super::moved_with(hit, &ui.grip.ivars().hits.borrow());
                    }
                    drop(pressed);
                    ui.grip.ivars().drawn.replace(drawn);
                    ui.grip.ivars().screen.set(screen);
                    ui.grip.setNeedsDisplay(true);
                    ui.shown = Some(sheet.generation);
                }
                let neighbour = open
                    .iter()
                    .find(|ui| ui.device != sheet.device && ui.panel.isVisible())
                    .map(|ui| ui.panel.frame())
                    .or_else(|| {
                        let p = settings.place_of_another(&sheet.device, &shown)?;
                        let height = p.width * HEIGHT_GUESS;
                        Some(NSRect::new(
                            NSPoint::new(p.x, p.top - height),
                            NSSize::new(p.width, height),
                        ))
                    });
                opened.extend(show(&open[at], &settings, neighbour, mtm));
            }
            for ui in open.iter() {
                ui.grip.light(settings.screen);
            }
        });
        keep_places(c, opened);
    }

    /// Returns where the window opened when it had no place yet.
    fn show(
        ui: &Ui,
        settings: &Settings,
        neighbour: Option<NSRect>,
        mtm: MainThreadMarker,
    ) -> Option<(String, Place)> {
        ui.panel
            .setAlphaValue(f64::from(settings.opacity_of(&ui.device)) / 100.0);
        if ui.grip.ivars().buttons.replace(settings.buttons) != settings.buttons {
            if !settings.buttons {
                ui.grip.release();
                ui.grip.ivars().pressed.replace(None);
                ui.grip.ivars().over.replace(None);
            }
            ui.grip.setNeedsDisplay(true);
        }
        let level = if settings.front {
            NSStatusWindowLevel
        } else {
            NSNormalWindowLevel
        };
        if ui.panel.level() != level {
            ui.panel.setLevel(level);
        }
        let visible = ui.panel.isVisible();
        let saved = settings.places.get(&ui.device).copied();
        // Not under the mouse: where a drag ends is saved then.
        let d = ui.grip.ivars();
        if !visible || !(d.moving.get() || d.held.get()) {
            let place = saved.or_else(|| visible.then(|| place_of(ui.panel.frame())));
            ui.panel
                .setFrame_display(placed_frame(place, neighbour, ui.ratio, mtm), true);
        }
        if !visible {
            ui.panel.orderFrontRegardless();
        }
        (!visible && saved.is_none()).then(|| (ui.device.clone(), place_of(ui.panel.frame())))
    }

    fn place_of(f: NSRect) -> Place {
        Place {
            x: f.origin.x,
            top: f.origin.y + f.size.height,
            width: f.size.width,
        }
    }

    /// The saved place, or next to the window of another device, or near the bottom left of the
    /// main screen.
    fn placed_frame(
        place: Option<Place>,
        neighbour: Option<NSRect>,
        ratio: f64,
        mtm: MainThreadMarker,
    ) -> NSRect {
        let (min, max) = width_limits(1.0 / ratio);
        let width = place.map_or(WIDTH_FIRST, |p| p.width).clamp(min, max);
        let size = NSSize::new(width, width / ratio);
        let screens: Vec<NSRect> = NSScreen::screens(mtm)
            .iter()
            .map(|x| x.visibleFrame())
            .collect();
        if let Some(p) = place {
            let frame = NSRect::new(NSPoint::new(p.x, p.top - size.height), size);
            if screens.iter().any(|v| overlaps(v, &frame)) {
                return frame;
            }
        }
        let span = |r: &NSRect| (r.origin.x, r.origin.x + r.size.width);
        if let Some(n) = neighbour
            && let Some(screen) = screens.iter().find(|v| overlaps(v, &n))
            && let Some(x) = beside(span(&n), width, span(screen))
        {
            // Level with the top of the other one, unless the bottom would leave the screen.
            let y = (n.origin.y + n.size.height - size.height).max(screen.origin.y);
            return NSRect::new(NSPoint::new(x, y), size);
        }
        let base =
            NSScreen::mainScreen(mtm).map_or(NSPoint::new(0.0, 0.0), |m| m.visibleFrame().origin);
        NSRect::new(NSPoint::new(base.x + 40.0, base.y + 40.0), size)
    }

    /// At least a grabbable corner of `b` lies on `a`.
    fn overlaps(a: &NSRect, b: &NSRect) -> bool {
        const VISIBLE: f64 = 40.0;
        let w =
            (a.origin.x + a.size.width).min(b.origin.x + b.size.width) - a.origin.x.max(b.origin.x);
        let h = (a.origin.y + a.size.height).min(b.origin.y + b.size.height)
            - a.origin.y.max(b.origin.y);
        w >= VISIBLE && h >= VISIBLE
    }

    fn open_panel(mtm: MainThreadMarker, device: String) -> Ui {
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(520.0, 320.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: the window is owned by `Ui`, so AppKit must not release it on close.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        panel.setTitle(&NSString::from_str(t("Pattyチートシート")));

        let fill = NSAutoresizingMaskOptions::ViewWidthSizable
            | NSAutoresizingMaskOptions::ViewHeightSizable;
        let content = NSView::initWithFrame(NSView::alloc(mtm), rect);
        let picture = NSImageView::initWithFrame(NSImageView::alloc(mtm), rect);
        picture.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        picture.setAutoresizingMask(fill);
        let grip = GripView::new(mtm, rect);
        grip.ivars().device.replace(device.clone());
        grip.setAutoresizingMask(fill);
        content.addSubview(&picture);
        content.addSubview(&grip);
        panel.setContentView(Some(&content));

        Ui {
            device,
            panel,
            picture,
            grip,
            shown: None,
            ratio: 1.6,
        }
    }

    fn close(ui: &Ui) {
        // Hidden while pressed: the mouse button going up would never be seen.
        ui.grip.release();
        ui.panel.orderOut(None);
    }

    #[derive(Default)]
    struct Drag {
        resizing: Cell<bool>,
        hover: Cell<bool>,
        start: Cell<NSPoint>,
        frame: Cell<NSRect>,
        buttons: Cell<bool>,
        hits: RefCell<Vec<Hit>>,
        device: RefCell<String>,
        /// The one the picture was made for, so what runs is what is written on it.
        drawn: RefCell<Drawn>,
        /// The control drawn as pressed; a moment longer than it is held, or a click would not show.
        pressed: RefCell<Option<Hit>>,
        /// The control under the pointer, while the picture is used as buttons.
        over: RefCell<Option<Hit>>,
        held: Cell<bool>,
        /// A knob pressed and not turned yet, with the picture it was pressed on: `turns_knob`.
        waiting: RefCell<Option<(Drawn, Hit)>>,
        moving: Cell<bool>,
        /// Where the screen of the device is.
        screen: Cell<Option<Area>>,
        /// What the screen shows, and what that was made from; None while it is not to be shown.
        lit: RefCell<Option<(Arc<Canvas>, Retained<NSImage>)>>,
    }

    #[repr(C)]
    struct RawCgEvent {
        _private: [u8; 0],
    }

    // SAFETY: how AppKit declares `CGEventRef`.
    unsafe impl RefEncode for RawCgEvent {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventGetIntegerValueField(event: *const RawCgEvent, field: u32) -> i64;
    }

    /// Whether Patty sent the click itself (`sender::click`).
    fn is_own_click(event: &NSEvent) -> bool {
        // SAFETY: an accessor without arguments; what it returns lives as long as `event`.
        let raw: *mut RawCgEvent = unsafe { msg_send![event, CGEvent] };
        !raw.is_null()
            // SAFETY: `raw` is a live event, checked not to be null.
            && unsafe { CGEventGetIntegerValueField(raw, EventField::EVENT_SOURCE_USER_DATA) }
                == crate::sender::OWN_EVENT_MARK
    }

    /// The picture and control of a press; no picture for a release.
    type PressJob = (Option<Drawn>, Hit);

    /// Presses and releases in order, away from the main thread: sending keys can wait.
    fn press(drawn: Option<Drawn>, hit: Hit) {
        static QUEUE: OnceLock<Mutex<std::sync::mpsc::Sender<PressJob>>> = OnceLock::new();
        let queue = QUEUE.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<PressJob>();
            spawn("patty-float-press", move || {
                for (drawn, hit) in rx {
                    if let Some(shared) = CTX.get().and_then(|c| c.shared.upgrade()) {
                        let on = drawn.is_some();
                        let (sheet, preset) = drawn.unwrap_or((COMMON_PROFILE.into(), None));
                        shared.on_screen_press(
                            &sheet,
                            &hit.key,
                            on,
                            preset.as_deref(),
                            hit.is_long(),
                        );
                    }
                }
            });
            Mutex::new(tx)
        });
        let sent = queue
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send((drawn, hit));
        if let Err(e) = sent {
            eprintln!("Patty: could not press from the cheat sheet: {e}");
        }
    }

    /// Side of the bottom right corner that resizes instead of moving.
    const CORNER: f64 = CORNER_MAC;

    define_class!(
        // SAFETY: NSView has no subclassing requirements that are broken here, and no Drop is added.
        #[unsafe(super(NSView))]
        #[thread_kind = MainThreadOnly]
        #[name = "PattyFloatGrip"]
        #[ivars = Drag]
        struct GripView;

        impl GripView {
            #[unsafe(method(acceptsFirstMouse:))]
            fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
                true
            }

            #[unsafe(method(mouseEntered:))]
            fn mouse_entered(&self, _event: &NSEvent) {
                if !super::mouse_button_down() {
                    self.release();
                }
                self.set_hover(true);
            }

            #[unsafe(method(mouseExited:))]
            fn mouse_exited(&self, _event: &NSEvent) {
                if !super::mouse_button_down() {
                    self.release();
                }
                self.ivars().over.replace(None);
                self.set_hover(false);
            }

            #[unsafe(method(mouseMoved:))]
            fn mouse_moved(&self, event: &NSEvent) {
                let d = self.ivars();
                let over = (self.hit_at(event.locationInWindow()))
                    .filter(|_| d.buttons.get());
                if *d.over.borrow() != over {
                    d.over.replace(over);
                    self.setNeedsDisplay(true);
                }
            }

            #[unsafe(method(drawRect:))]
            fn draw_rect(&self, _dirty: NSRect) {
                self.draw_screen();
                self.draw_shades();
                if !self.ivars().hover.get() {
                    return;
                }
                let right = self.bounds().size.width;
                if let Some((inset, corner)) = grip_hit_band(right, CORNER, 1.0) {
                    let side = corner - inset;
                    let hit_rect = NSRect::new(
                        NSPoint::new(right - corner, inset),
                        NSSize::new(side, side),
                    );
                    // As faint on a sheet that lets more through, and still there.
                    let sheet = self.window().map_or(1.0, |w| w.alphaValue());
                    let least = f64::from(OPACITY_MIN) / 100.0;
                    NSColor::colorWithWhite_alpha(0.0, MAC_GRIP_HIT_ALPHA / sheet.max(least))
                        .setFill();
                    NSBezierPath::fillRect(hit_rect);
                }
                let inset = grip_inset(right, 1.0);
                NSColor::colorWithWhite_alpha(0.25, 0.9).setStroke();
                let path = NSBezierPath::bezierPath();
                path.setLineWidth(GRIP_LINE_WIDTH);
                path.setLineCapStyle(NSLineCapStyle::Round);
                for k in GRIP_OFFSETS {
                    path.moveToPoint(NSPoint::new(
                        right - inset - k,
                        inset + GRIP_END_MARGIN,
                    ));
                    path.lineToPoint(NSPoint::new(
                        right - inset - GRIP_END_MARGIN,
                        inset + k,
                    ));
                }
                path.stroke();
            }

            #[unsafe(method(mouseDown:))]
            fn mouse_down(&self, event: &NSEvent) {
                // A click of an action that lands here would run the control under it, over and over.
                if is_own_click(event) {
                    return;
                }
                let Some(window) = self.window() else { return };
                let p = event.locationInWindow();
                let d = self.ivars();
                d.moving.set(false);
                d.start.set(NSEvent::mouseLocation());
                d.frame.set(window.frame());
                // Clicking does not make Patty active, so AppKit would leave it below the others.
                if let Some(window) = self.window() {
                    window.orderFrontRegardless();
                }
                if self.press_at(p) {
                    return;
                }
                let width = self.bounds().size.width;
                let corner = corner_size(width, CORNER, 1.0);
                d.moving.set(true);
                d.resizing.set(p.x > width - corner && p.y < corner);
            }

            #[unsafe(method(mouseDragged:))]
            fn mouse_dragged(&self, _event: &NSEvent) {
                let Some(window) = self.window() else { return };
                let d = self.ivars();
                if self.left_knob() {
                    self.release();
                    d.pressed.replace(None);
                    d.over.replace(None);
                    d.resizing.set(false);
                    d.moving.set(true);
                    self.setNeedsDisplay(true);
                }
                if !d.moving.get() {
                    return;
                }
                let (start, now, from) = (d.start.get(), NSEvent::mouseLocation(), d.frame.get());
                let (dx, dy) = (now.x - start.x, now.y - start.y);
                let mut f = from;
                if d.resizing.get() {
                    let (min, max) = width_limits(from.size.height / from.size.width);
                    f.size.width = (from.size.width + dx).clamp(min, max);
                    f.size.height = f.size.width * from.size.height / from.size.width;
                    f.origin.y = from.origin.y + from.size.height - f.size.height;
                } else {
                    f.origin.x += dx;
                    f.origin.y += dy;
                }
                window.setFrame_display(f, true);
            }

            #[unsafe(method(mouseUp:))]
            fn mouse_up(&self, _event: &NSEvent) {
                if !self.left_knob()
                    && let Some((drawn, hit)) = self.ivars().waiting.take()
                    && self.ivars().pressed.borrow().is_some()
                {
                    press(Some(drawn), hit);
                }
                self.release();
                self.finish_move();
            }

            #[unsafe(method(rightMouseDown:))]
            fn right_mouse_down(&self, event: &NSEvent) {
                // The menu takes the mouse button going up.
                self.release();
                self.finish_move();
                let menu = self.build_menu();
                // A pad can close this window while the menu is open, and the menu calls back here.
                let _alive = (objc2::Message::retain(self), self.window());
                NSMenu::popUpContextMenu_withEvent_forView(&menu, event, self);
            }

            #[unsafe(method(pickDevice:))]
            fn pick_device(&self, item: &NSMenuItem) {
                let Some(c) = CTX.get() else { return };
                let devices = lock(c).devices.clone();
                let Some(id) = usize::try_from(item.tag())
                    .ok()
                    .and_then(|i| devices.get(i).map(|d| d.id.clone()))
                else {
                    return;
                };
                // From another thread, for the same reason as in `pick_off`.
                spawn("patty-float-device", move || {
                    report(change(|s| s.toggle_device(&id, &devices)));
                    choose_opening();
                });
            }

            #[unsafe(method(pickOpacity:))]
            fn pick_opacity(&self, item: &NSMenuItem) {
                if let Ok(v) = u8::try_from(item.tag()) {
                    let device = self.ivars().device.borrow().clone();
                    report(change(|s| s.set_opacity(&device, v)));
                }
            }

            #[unsafe(method(pickButtons:))]
            fn pick_buttons(&self, _item: &NSMenuItem) {
                report(change(|s| s.buttons = !s.buttons));
            }

            #[unsafe(method(pickScreen:))]
            fn pick_screen(&self, _item: &NSMenuItem) {
                report(change(|s| s.screen = !s.screen));
            }

            #[unsafe(method(pickFront:))]
            fn pick_front(&self, _item: &NSMenuItem) {
                report(change(|s| s.front = !s.front));
            }

            #[unsafe(method(pickOff:))]
            fn pick_off(&self, _item: &NSMenuItem) {
                // From another thread, so the window is not released while AppKit still handles this click.
                std::thread::spawn(|| report(set_on(false, None)));
            }
        }
    );

    fn report(r: Result<(), String>) {
        if let Err(e) = r {
            eprintln!("Patty: {e}");
        }
    }

    impl GripView {
        /// Saves where a drag left the window.
        fn finish_move(&self) {
            if !self.ivars().moving.replace(false) {
                return;
            }
            let Some(window) = self.window() else { return };
            // A click that moved nothing: a place it was only lent, with its display away, is not kept.
            if window.frame() == self.ivars().frame.get() {
                return;
            }
            let device = self.ivars().device.borrow().clone();
            let place = place_of(window.frame());
            report(change(|s| {
                s.places.insert(device, place);
            }));
        }

        fn new(mtm: MainThreadMarker, rect: NSRect) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(Drag::default());
            // SAFETY: initWithFrame: is NSView's designated initializer.
            let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: rect] };
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: the owner is the view itself, which outlives its tracking area.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    rect,
                    options,
                    Some(&view),
                    None,
                )
            };
            view.addTrackingArea(&area);
            view
        }

        /// The control at `p` that a press there would run.
        fn hit_at(&self, p: NSPoint) -> Option<Hit> {
            let d = self.ivars();
            let size = self.bounds().size;
            if size.width <= 0.0 || size.height <= 0.0 {
                return None;
            }
            let (x, y) = (p.x / size.width, 1.0 - p.y / size.height);
            let works = |h: &&Hit| d.buttons.get() && h.contains(x, y);
            d.hits.borrow().iter().find(works).cloned()
        }

        /// Presses the control at `p`, if the picture is used as buttons and there is one.
        fn press_at(&self, p: NSPoint) -> bool {
            // Left over if the mouse button going up was never seen.
            self.release();
            let d = self.ivars();
            let Some(hit) = self.hit_at(p) else {
                return false;
            };
            let drawn = d.drawn.borrow().clone();
            if hit.turns_knob() {
                d.waiting.replace(Some((drawn, hit.clone())));
            } else {
                press(Some(drawn), hit.clone());
            }
            // Pressed without moving there first.
            let over = d.over.take().filter(|over| *over == hit);
            d.over.replace(over);
            d.pressed.replace(Some(hit));
            d.held.set(true);
            self.setNeedsDisplay(true);
            true
        }

        /// Whether a knob is waiting to be let go of, and the pointer has gone too far for that.
        fn left_knob(&self) -> bool {
            let d = self.ivars();
            let (start, now) = (d.start.get(), NSEvent::mouseLocation());
            d.waiting.borrow().is_some()
                && moves_window(now.x - start.x, now.y - start.y, KNOB_SLACK)
        }

        /// A knob still waiting is not turned.
        fn release(&self) {
            let d = self.ivars();
            let turned = d.waiting.take().is_none();
            if !d.held.replace(false) {
                return;
            }
            if let Some(hit) = d.pressed.borrow().as_ref().filter(|_| turned) {
                press(None, hit.clone());
            }
            // Of two quick clicks, only the later one ends the shade.
            static RELEASES: AtomicU64 = AtomicU64::new(0);
            let this = RELEASES.fetch_add(1, Ordering::Relaxed) + 1;
            spawn("patty-float-release", move || {
                std::thread::sleep(Duration::from_millis(SHADE_AFTER_MS.into()));
                if RELEASES.load(Ordering::Relaxed) != this {
                    return;
                }
                let Some(c) = CTX.get() else { return };
                let cleared = c.app.run_on_main_thread(|| {
                    UI.with_borrow(|open| {
                        for ui in open.iter().filter(|u| !u.grip.ivars().held.get()) {
                            ui.grip.ivars().pressed.replace(None);
                            ui.grip.setNeedsDisplay(true);
                        }
                    });
                });
                if let Err(e) = cleared {
                    eprintln!("Patty: could not redraw the cheat sheet: {e}");
                }
            });
        }

        /// Takes what the screen of the device shows now.
        fn light(&self, on: bool) {
            let d = self.ivars();
            let canvas = (on && d.screen.get().is_some())
                .then(crate::lcd::picture)
                .flatten();
            let same = match (d.lit.borrow().as_ref(), &canvas) {
                (Some((from, _)), Some(canvas)) => Arc::ptr_eq(from, canvas),
                (None, None) => true,
                _ => false,
            };
            if same {
                return;
            }
            let lit = canvas.and_then(|canvas| {
                let png = canvas
                    .png()
                    .map_err(|e| eprintln!("Patty: could not show the screen: {e}"))
                    .ok()?;
                let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&png))?;
                Some((canvas, image))
            });
            d.lit.replace(lit);
            self.setNeedsDisplay(true);
        }

        fn draw_screen(&self) {
            let d = self.ivars();
            if let (Some(at), Some((_, image))) = (d.screen.get(), d.lit.borrow().as_ref()) {
                let size = self.bounds().size;
                image.drawInRect(NSRect::new(
                    NSPoint::new(at.x * size.width, (1.0 - at.y - at.h) * size.height),
                    NSSize::new(at.w * size.width, at.h * size.height),
                ));
            }
        }

        fn draw_shades(&self) {
            let d = self.ivars();
            let pressed = d.pressed.borrow().clone();
            let over = d.over.borrow().clone();
            if let Some(over) = over.filter(|h| d.buttons.get() && pressed.as_ref() != Some(h)) {
                self.shade(&over, SHADE_OVER);
            }
            if let Some(pressed) = pressed {
                self.shade(&pressed, SHADE_PRESSED);
            }
        }

        /// Darkens a control, or lights up a dark one. Of a half, only the outer corners are round.
        fn shade(&self, hit: &Hit, alpha: f64) {
            let size = self.bounds().size;
            let rect = NSRect::new(
                NSPoint::new(hit.x * size.width, (1.0 - hit.y - hit.h) * size.height),
                NSSize::new(hit.w * size.width, hit.h * size.height),
            );
            let r = hit.r * size.width;
            NSColor::colorWithWhite_alpha(
                if hit.light { 1.0 } else { 0.0 },
                super::shade_of(hit, alpha),
            )
            .setFill();
            let Some(half) = hit.half else {
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r).fill();
                return;
            };
            let r = r.min(rect.size.height).min(rect.size.width / 2.0);
            let (left, right) = (rect.origin.x, rect.origin.x + rect.size.width);
            let (low, high) = (rect.origin.y, rect.origin.y + rect.size.height);
            let (split, outer) = match half {
                Half::Top => (low, high),
                Half::Bottom => (high, low),
            };
            let path = NSBezierPath::bezierPath();
            path.moveToPoint(NSPoint::new(left, split));
            path.appendBezierPathWithArcFromPoint_toPoint_radius(
                NSPoint::new(left, outer),
                NSPoint::new(right, outer),
                r,
            );
            path.appendBezierPathWithArcFromPoint_toPoint_radius(
                NSPoint::new(right, outer),
                NSPoint::new(right, split),
                r,
            );
            path.lineToPoint(NSPoint::new(right, split));
            path.closePath();
            path.fill();
        }

        fn set_hover(&self, on: bool) {
            self.ivars().hover.set(on);
            self.setNeedsDisplay(true);
        }

        fn add_item(
            &self,
            menu: &NSMenu,
            title: &str,
            action: objc2::runtime::Sel,
            tag: isize,
            on: bool,
        ) {
            let mtm = self.mtm();
            // SAFETY: every selector passed here is defined on GripView above.
            unsafe {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(action),
                    &NSString::from_str(""),
                );
                item.setTarget(Some(self));
                item.setTag(tag);
                item.setState(if on {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                menu.addItem(&item);
            }
        }

        fn build_menu(&self) -> Retained<NSMenu> {
            let mtm = self.mtm();
            let menu = NSMenu::new(mtm);
            let Some(c) = CTX.get() else { return menu };
            let (settings, devices) = {
                let inner = lock(c);
                (inner.settings.clone(), inner.devices.clone())
            };
            let shown = settings.shown(&devices);
            if devices.len() > 1 {
                for (i, d) in devices.iter().enumerate() {
                    let on = shown.contains(&d.id);
                    self.add_item(&menu, &d.name, sel!(pickDevice:), i as isize, on);
                }
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let sub = NSMenu::new(mtm);
            let opacity = settings.opacity_of(&self.ivars().device.borrow());
            for v in (OPACITY_MIN..=OPACITY_MAX).rev().step_by(10) {
                self.add_item(
                    &sub,
                    &format!("{v}%"),
                    sel!(pickOpacity:),
                    isize::from(v),
                    v == super::opacity_in_menu(opacity),
                );
            }
            let parent = NSMenuItem::new(mtm);
            parent.setTitle(&NSString::from_str(t("不透明度")));
            parent.setSubmenu(Some(&sub));
            menu.addItem(&parent);
            self.add_item(
                &menu,
                t("常に最前面に表示"),
                sel!(pickFront:),
                0,
                settings.front,
            );
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            self.add_item(
                &menu,
                t("クリックでアクションを動作させる"),
                sel!(pickButtons:),
                0,
                settings.buttons,
            );
            if self.ivars().screen.get().is_some() && crate::lcd::offered() {
                self.add_item(
                    &menu,
                    t("ディスプレイをオン"),
                    sel!(pickScreen:),
                    0,
                    settings.screen,
                );
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            self.add_item(&menu, t("隠す"), sel!(pickOff:), 0, false);
            menu
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn overlap_needs_a_grabbable_corner() {
            let r = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
            let screen = r(0.0, 0.0, 1000.0, 800.0);
            assert!(overlaps(&screen, &r(100.0, 100.0, 300.0, 200.0)));
            assert!(overlaps(&screen, &r(-250.0, 100.0, 300.0, 200.0)));
            assert!(!overlaps(&screen, &r(-280.0, 100.0, 300.0, 200.0)));
            assert!(!overlaps(&screen, &r(1200.0, 100.0, 300.0, 200.0)));
        }
    }
}

#[cfg(any(target_os = "windows", test))]
mod win_math {
    use std::sync::Arc;

    use super::{
        Area, CORNER_WIN, GRIP_END_MARGIN, GRIP_LINE_WIDTH, GRIP_OFFSETS, Half, Hit, OPACITY_MAX,
        OPACITY_MIN, beside, corner_size, grip_inset, in_grip_hit_band, min_hit_alpha,
    };
    use crate::lcd::draw::Canvas;

    pub const CMD_DEVICE_BASE: u32 = 1000;
    pub const CMD_OPACITY_BASE: u32 = 2000;
    pub const CMD_FRONT: u32 = 3001;
    pub const CMD_HIDE: u32 = 3002;
    pub const CMD_BUTTONS: u32 = 3003;
    pub const CMD_SCREEN: u32 = 3004;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct WinRect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    /// True when at least a 40x40 physical-pixel corner is inside the monitor work area.
    pub fn overlaps_work_area(work: WinRect, win: WinRect) -> bool {
        let left = work.left.max(win.left);
        let right = work.right.min(win.right);
        let top = work.top.max(win.top);
        let bottom = work.bottom.min(win.bottom);
        (right - left) >= 40 && (bottom - top) >= 40
    }

    /// Picks the saved top-left position when still reachable on any monitor, otherwise bottom-left of primary.
    pub fn place_window(
        saved_x: Option<f64>,
        saved_top: Option<f64>,
        width: i32,
        height: i32,
        works: &[WinRect],
        primary: WinRect,
    ) -> (i32, i32) {
        if let (Some(x), Some(top)) = (saved_x, saved_top) {
            let lx = x.round() as i32;
            let ty = top.round() as i32;
            let candidate = WinRect {
                left: lx,
                top: ty,
                right: lx.saturating_add(width),
                bottom: ty.saturating_add(height),
            };
            if works.iter().any(|&w| overlaps_work_area(w, candidate)) {
                return (lx, ty);
            }
        }
        let x = primary.left.saturating_add(40);
        let y = primary
            .bottom
            .saturating_sub(height)
            .saturating_sub(40)
            .max(primary.top);
        (x, y)
    }

    /// Next to the window of another device, level with its top.
    pub fn place_beside(
        other: WinRect,
        width: i32,
        height: i32,
        works: &[WinRect],
    ) -> Option<(f64, f64)> {
        let work = works.iter().find(|&&w| overlaps_work_area(w, other))?;
        let x = beside(
            (f64::from(other.left), f64::from(other.right)),
            f64::from(width),
            (f64::from(work.left), f64::from(work.right)),
        )?;
        let y = other
            .top
            .min(work.bottom.saturating_sub(height))
            .max(work.top);
        Some((x, f64::from(y)))
    }

    pub fn opacity_to_alpha(opacity: u8) -> u8 {
        let clamped = opacity.clamp(OPACITY_MIN, OPACITY_MAX) as u16;
        ((clamped * 255 + 50) / 100) as u8
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum MenuAction {
        Device(usize),
        Opacity(u8),
        ToggleButtons,
        ToggleScreen,
        ToggleFront,
        Hide,
    }

    pub fn decode_menu_cmd(cmd: u32, device_count: usize) -> Option<MenuAction> {
        if cmd >= CMD_DEVICE_BASE && cmd < CMD_DEVICE_BASE + device_count as u32 {
            return Some(MenuAction::Device((cmd - CMD_DEVICE_BASE) as usize));
        }
        if (CMD_OPACITY_BASE + u32::from(OPACITY_MIN)..=CMD_OPACITY_BASE + u32::from(OPACITY_MAX))
            .contains(&cmd)
        {
            return Some(MenuAction::Opacity((cmd - CMD_OPACITY_BASE) as u8));
        }
        match cmd {
            CMD_BUTTONS => Some(MenuAction::ToggleButtons),
            CMD_SCREEN => Some(MenuAction::ToggleScreen),
            CMD_FRONT => Some(MenuAction::ToggleFront),
            CMD_HIDE => Some(MenuAction::Hide),
            _ => None,
        }
    }

    pub fn is_shell_tray_class(class_name: &str) -> bool {
        matches!(
            class_name,
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        )
    }

    /// True when a foreground-change event should not leave the initial `opening` state or switch profiles:
    /// either the taskbar/tray shell took focus temporarily, or focus merely returned to the same window
    /// that was already in front when the sheet was opened (e.g. after closing a context or tray menu).
    pub fn should_ignore_foreground_switch(
        opening: bool,
        opened_fg: Option<isize>,
        current_fg: isize,
        class_name: &str,
    ) -> bool {
        if is_shell_tray_class(class_name) {
            return true;
        }
        opening && opened_fg == Some(current_fg)
    }

    /// Windows `MI_WP_SIGNATURE` mask (`0xFF515700`) identifying mouse messages synthesized from
    /// pen (Windows Ink) or touch input.
    pub fn is_pen_or_touch_extra_info(extra: usize) -> bool {
        (extra & 0xFFFF_FF00) == 0xFF51_5700
    }

    /// Decides whether the 16ms drag-tracking timer should end the drag.
    /// For regular mouse input (`trust_async_key == true`), releasing before the first timer tick
    /// ends immediately so quick clicks cannot stick. For pen/touch-synthesized messages where
    /// `GetAsyncKeyState` may stay false while dragging, only end via timer if press was observed.
    pub fn should_end_drag_on_timer(
        trust_async_key: bool,
        saw_async_down: bool,
        async_down: bool,
    ) -> bool {
        if async_down {
            return false;
        }
        trust_async_key || saw_async_down
    }

    /// Darkens a control in premultiplied BGRA8 pixels, or lights up a dark one. Of a half, only the
    /// outer corners are round.
    pub fn shade_hit(bgra: &mut [u8], width: u32, height: u32, hit: &Hit, alpha: f64) {
        let (wf, hf) = (f64::from(width), f64::from(height));
        let (left, right) = (hit.x * wf, (hit.x + hit.w) * wf);
        let (top, bottom) = (hit.y * hf, (hit.y + hit.h) * hf);
        // The whole control: its corners are cut off, then the other half.
        let (whole_top, whole_bottom) = match hit.half {
            None => (top, bottom),
            Some(Half::Top) => (top, bottom + bottom - top),
            Some(Half::Bottom) => (top + top - bottom, bottom),
        };
        let (cx, cy) = ((left + right) / 2.0, (whole_top + whole_bottom) / 2.0);
        let (hw, hh) = ((right - left) / 2.0, (whole_bottom - whole_top) / 2.0);
        let r = (hit.r * wf).min(hw).min(hh);
        let alpha = super::shade_of(hit, alpha);
        let white = if hit.light { 255.0 } else { 0.0 };
        let from = |v: f64| (v.floor() - 1.0).max(0.0) as u32;
        let to = |v: f64, max: u32| ((v.ceil() + 1.0).max(0.0) as u32).min(max);
        for py in from(top)..to(bottom, height) {
            let y = f64::from(py) + 0.5;
            for px in from(left)..to(right, width) {
                let x = f64::from(px) + 0.5;
                let (qx, qy) = ((x - cx).abs() - hw + r, (y - cy).abs() - hh + r);
                let corner = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let d = corner.max(top - y).max(y - bottom);
                let a = (0.5 - d).clamp(0.0, 1.0) * alpha;
                if a <= 0.0 {
                    continue;
                }
                let at = ((py * width + px) * 4) as usize;
                for (i, v) in bgra[at..at + 4].iter_mut().enumerate() {
                    let over = if i == 3 { 255.0 } else { white };
                    *v = (over * a + f64::from(*v) * (1.0 - a)).round() as u8;
                }
            }
        }
    }

    /// Puts what the screen of the device shows into premultiplied BGRA8 pixels. It is opaque.
    pub fn put_screen(
        bgra: &mut [u8],
        width: u32,
        height: u32,
        at: Area,
        screen: &image::RgbaImage,
    ) {
        let edge = |v: f64, size: u32| (v * f64::from(size)).round().clamp(0.0, size.into()) as u32;
        let (left, right) = (edge(at.x, width), edge(at.x + at.w, width));
        let (top, bottom) = (edge(at.y, height), edge(at.y + at.h, height));
        if right <= left || bottom <= top {
            return;
        }
        let small = image::imageops::resize(
            screen,
            right - left,
            bottom - top,
            image::imageops::FilterType::Triangle,
        );
        for (x, y, p) in small.enumerate_pixels() {
            let i = (((top + y) * width + left + x) * 4) as usize;
            bgra[i..i + 4].copy_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }

    /// The picture as large as its window, in premultiplied BGRA8, with the screen of the device but no shade on it.
    /// Kept because scaling takes far longer than all the rest of a repaint.
    #[derive(Default)]
    pub struct Scaled {
        from: Option<Arc<image::RgbaImage>>,
        width: u32,
        height: u32,
        lit: Option<(Area, Arc<Canvas>)>,
        pub(super) bgra: Vec<u8>,
    }

    impl Scaled {
        /// Scales only what is another one than last time, or all of it for another size.
        pub fn get(
            &mut self,
            picture: &Arc<image::RgbaImage>,
            screen: Option<&(Area, Arc<Canvas>)>,
            width: u32,
            height: u32,
        ) -> &[u8] {
            // The screen is opaque: a new one covers the last one at the same place.
            let covers = match (&self.lit, screen) {
                (Some((was, _)), Some((at, _))) => was == at,
                (Some(_), None) => false,
                (None, _) => true,
            };
            let same = (self.from.as_ref()).is_some_and(|from| Arc::ptr_eq(from, picture))
                && (self.width, self.height) == (width, height);
            if !same || !covers {
                self.lit = None;
                self.bgra = if picture.dimensions() == (width, height) {
                    rgba_to_premultiplied_bgra(picture.as_raw())
                } else {
                    let filter = image::imageops::FilterType::Triangle;
                    let small = image::imageops::resize(picture.as_ref(), width, height, filter);
                    rgba_to_premultiplied_bgra(small.as_raw())
                };
                self.from = Some(Arc::clone(picture));
                (self.width, self.height) = (width, height);
            }
            if let Some((at, canvas)) = screen
                && !(self.lit.as_ref()).is_some_and(|(_, was)| Arc::ptr_eq(was, canvas))
            {
                let size = crate::lcd::draw::SIZE as u32;
                if let Some(pixels) = image::RgbaImage::from_raw(size, size, canvas.rgba()) {
                    put_screen(&mut self.bgra, width, height, *at, &pixels);
                }
                self.lit = Some((*at, Arc::clone(canvas)));
            }
            &self.bgra
        }
    }

    /// Converts straight RGBA8 pixels to premultiplied BGRA8 for Win32 `UpdateLayeredWindow`.
    pub fn rgba_to_premultiplied_bgra(rgba: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; rgba.len()];
        for (src, dst) in rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<4>().0.iter_mut())
        {
            let a = u16::from(src[3]);
            dst[0] = ((u16::from(src[2]) * a + 127) / 255) as u8;
            dst[1] = ((u16::from(src[1]) * a + 127) / 255) as u8;
            dst[2] = ((u16::from(src[0]) * a + 127) / 255) as u8;
            dst[3] = src[3];
        }
        out
    }

    /// Draws the 3-line bottom-right resize grip and its invisible hit-test backing over
    /// premultiplied BGRA8 pixels.
    pub fn draw_grip(out: &mut [u8], width: u32, height: u32, scale: f64, opacity: u8) {
        if width == 0 || height == 0 {
            return;
        }
        let s = scale.clamp(0.5, 4.0);
        let w_f = f64::from(width);
        let h_f = f64::from(height);
        let inset = grip_inset(w_f, s);
        let corner = corner_size(w_f, CORNER_WIN, s);
        let half_thick = (GRIP_LINE_WIDTH * 0.5 * s).max(0.5);
        let end_margin = GRIP_END_MARGIN * s;
        let offsets = GRIP_OFFSETS.map(|k| k * s);
        let hit_alpha = min_hit_alpha(opacity);
        let max_span = corner
            .max(inset + offsets[offsets.len() - 1] + half_thick + 1.0)
            .ceil() as i32;
        let x0 = (width as i32 - max_span).max(0);
        let y0 = (height as i32 - max_span).max(0);
        for y in y0..height as i32 {
            for x in x0..width as i32 {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let from_right = w_f - px;
                let from_bottom = h_f - py;
                let rx = from_right - inset;
                let ry = from_bottom - inset;
                let mut cov = 0.0f64;
                for &k in &offsets {
                    // Rounded-cap diagonal segment from (k, end_margin) to (end_margin, k)
                    // in inset-shifted bottom-right coordinates.
                    let dx = end_margin - k;
                    let dy = k - end_margin;
                    let len2 = dx * dx + dy * dy;
                    let t = if len2 > 0.0 {
                        (((rx - k) * dx + (ry - end_margin) * dy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dist = (rx - (k + t * dx)).hypot(ry - (end_margin + t * dy));
                    if dist < half_thick + 0.7 {
                        let c = ((half_thick + 0.7 - dist) / 0.7).clamp(0.0, 1.0);
                        cov = cov.max(c);
                    }
                }
                let idx = ((y as u32 * width + x as u32) * 4) as usize;
                if cov > 0.0 {
                    // Premultiplied src-over with dark neutral gray (60, 60, 60, alpha = 0.45 * cov).
                    let sa = 0.45 * cov;
                    let sr = 60.0 * sa;
                    let inv = 1.0 - sa;
                    let b = (sr + f64::from(out[idx]) * inv).round().clamp(0.0, 255.0) as u8;
                    let g = (sr + f64::from(out[idx + 1]) * inv)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    let r = (sr + f64::from(out[idx + 2]) * inv)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    let a = (sa * 255.0 + f64::from(out[idx + 3]) * inv)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    out[idx] = b;
                    out[idx + 1] = g;
                    out[idx + 2] = r;
                    out[idx + 3] = a;
                }
                if out[idx + 3] == 0
                    && in_grip_hit_band(from_right, from_bottom, w_f, CORNER_WIN, s)
                {
                    out[idx + 3] = hit_alpha;
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::win_math::{
        CMD_BUTTONS, CMD_DEVICE_BASE, CMD_FRONT, CMD_HIDE, CMD_OPACITY_BASE, CMD_SCREEN,
        MenuAction, Scaled, WinRect, decode_menu_cmd, draw_grip, is_pen_or_touch_extra_info,
        is_shell_tray_class, opacity_to_alpha, place_beside, place_window, shade_hit,
        should_end_drag_on_timer, should_ignore_foreground_switch,
    };
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::{MutexGuard, OnceLock, Weak};
    use std::time::Duration;

    use tauri::AppHandle;
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HGDIOBJ, HMONITOR, MONITORINFO, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
        VK_LBUTTON, VK_RBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetCursorPos, GetForegroundWindow,
        GetMessageExtraInfo, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId,
        HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_SIZENWSE, IsWindow, KillTimer, LoadCursorW,
        MA_NOACTIVATE, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
        MONITORINFOF_PRIMARY, PostMessageW, RegisterClassExW, SM_SWAPBUTTON, SW_SHOWNOACTIVATE,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetCursor, SetForegroundWindow,
        SetTimer, SetWindowPos, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenuEx, ULW_ALPHA, UpdateLayeredWindow, WINEVENT_OUTOFCONTEXT,
        WINEVENT_SKIPOWNPROCESS, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NULL, WM_RBUTTONUP, WM_SETCURSOR,
        WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };
    use windows::core::{BOOL, PCWSTR};

    const CORNER: f64 = CORNER_WIN;
    const CLASS_NAME: &str = "PattyFloatWindow";
    const DRAG_TIMER_ID: usize = 1;
    const RELEASED_TIMER_ID: usize = 2;

    use std::sync::atomic::Ordering;

    use crate::float_cache::{self, Image};
    use crate::lcd::draw::Canvas;

    struct Inner {
        settings: Settings,
        devices: Vec<Device>,
        images: HashMap<(String, String), Image>,
        generation: u64,
        profile: String,
        /// Just turned on, and no other app has come to the front since.
        opening: bool,
        /// The profile open on the page when it was turned on there.
        wanted: Option<String>,
        /// The profile open on the page in front, until all its pictures are here.
        next: Option<String>,
        /// Counts what the page asked for, so that an app that was in front before it does not take over.
        page_asked: u64,
        /// External foreground HWND when the sheet opened, so returning focus to the same window
        /// (after closing a tray or right-click menu) does not leave `opening`.
        opened_fg: Option<isize>,
    }

    impl Inner {
        /// The picture of this device.
        fn picture(&self, device: &str) -> (String, String) {
            (device.to_string(), self.profile.clone())
        }

        fn shown_devices(&self) -> Vec<String> {
            self.settings.shown(&self.devices)
        }

        /// Changes to `next` once every sheet has its picture: a sheet without one would close.
        fn show_next(&mut self) {
            let ready = |id: &String| {
                !self.settings.on || all_drawn(&self.images, &self.shown_devices(), id)
            };
            if self.next.as_ref().is_some_and(ready)
                && let Some(id) = self.next.take()
            {
                self.opening = false;
                self.profile = id;
            }
        }
    }

    struct Ctx {
        app: AppHandle,
        shared: Weak<Shared>,
        path: PathBuf,
        inner: Mutex<Inner>,
    }

    static CTX: OnceLock<Ctx> = OnceLock::new();
    static CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

    #[derive(Clone, Copy)]
    enum DragKind {
        Move,
        Resize,
    }

    #[derive(Clone, Copy)]
    struct DragState {
        kind: DragKind,
        start_cursor: POINT,
        start_rect: RECT,
        trust_async_key: bool,
        saw_async_down: bool,
    }

    struct PaintJob {
        hwnd: HWND,
        decoded: Arc<image::RgbaImage>,
        scaled: Rc<RefCell<Scaled>>,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        opacity: u8,
        draw_grip: bool,
        screen: Option<(Area, Arc<Canvas>)>,
        pressed: Option<Hit>,
        over: Option<Hit>,
    }

    /// The picture a knob was pressed on, and the move of the window that the press becomes when the
    /// pointer goes too far.
    struct Waiting {
        drawn: Drawn,
        drag: DragState,
    }

    /// The window of one device.
    struct Ui {
        device: String,
        hwnd: HWND,
        shown: Option<u64>,
        decoded: Option<Arc<image::RgbaImage>>,
        /// `decoded` at the size of the window.
        scaled: Rc<RefCell<Scaled>>,
        hits: Vec<Hit>,
        drawn: Drawn,
        /// Where the screen of the device is.
        screen: Option<Area>,
        /// What it shows; None while that is not to be shown.
        lit: Option<Arc<Canvas>>,
        buttons: bool,
        pressed: Option<Hit>,
        /// A knob pressed and not turned yet: `turns_knob`.
        waiting: Option<Waiting>,
        /// Let go of a moment ago, and still drawn as pressed.
        released: Option<Hit>,
        /// The control under the pointer, while the picture is used as buttons.
        over: Option<Hit>,
        ratio: f64,
        width: i32,
        height: i32,
        x: i32,
        y: i32,
        opacity: u8,
        front: bool,
        hovered: bool,
        tracking_leave: bool,
        drag: Option<DragState>,
    }

    impl Ui {
        /// Takes what the screen of the device shows now. False when that is what it had.
        fn light(&mut self, on: bool) -> bool {
            let lit = (on && self.screen.is_some())
                .then(crate::lcd::picture)
                .flatten();
            let same = match (&self.lit, &lit) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            self.lit = lit;
            !same
        }

        /// Whether a knob is waiting to be let go of, and the pointer at `pt` has gone too far for that.
        fn left_knob(&self, pt: POINT) -> bool {
            self.waiting.as_ref().is_some_and(|w| {
                let from = w.drag.start_cursor;
                let slack = KNOB_SLACK * window_scale(self.hwnd);
                moves_window(f64::from(pt.x - from.x), f64::from(pt.y - from.y), slack)
            })
        }

        /// Ends the press, and returns what was pressed. A knob still waiting is not turned.
        fn let_go(&mut self) -> Option<Hit> {
            let turned = self.waiting.take().is_none();
            let hit = self.pressed.take()?;
            if turned {
                press(None, hit.clone());
            }
            Some(hit)
        }

        /// The control that a press at `pt`, on the screen, would run.
        fn hit_at(&self, pt: POINT) -> Option<Hit> {
            let mut rc = RECT::default();
            unsafe { GetWindowRect(self.hwnd, &mut rc) }.ok()?;
            let (w, h) = (f64::from(rc.right - rc.left), f64::from(rc.bottom - rc.top));
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let (x, y) = (f64::from(pt.x - rc.left) / w, f64::from(pt.y - rc.top) / h);
            let works = |h: &&Hit| self.buttons && h.contains(x, y);
            self.hits.iter().find(works).cloned()
        }

        fn paint_job(&self) -> Option<PaintJob> {
            let pressed = self.pressed.as_ref().or(self.released.as_ref());
            let over = (self.over.as_ref()).filter(|h| self.buttons && pressed != Some(*h));
            Some(PaintJob {
                hwnd: self.hwnd,
                decoded: Arc::clone(self.decoded.as_ref()?),
                scaled: Rc::clone(&self.scaled),
                x: self.x,
                y: self.y,
                width: self.width,
                height: self.height,
                opacity: self.opacity,
                draw_grip: self.hovered,
                screen: self.screen.zip(self.lit.clone()),
                pressed: pressed.cloned(),
                over: over.cloned(),
            })
        }
    }

    /// The picture and control of a press; no picture for a release.
    type PressJob = (Option<Drawn>, Hit);

    /// Presses and releases in order, away from the main thread: sending keys can wait.
    fn press(drawn: Option<Drawn>, hit: Hit) {
        static QUEUE: OnceLock<Mutex<std::sync::mpsc::Sender<PressJob>>> = OnceLock::new();
        let queue = QUEUE.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<PressJob>();
            spawn("patty-float-press", move || {
                for (drawn, hit) in rx {
                    if let Some(shared) = CTX.get().and_then(|c| c.shared.upgrade()) {
                        let on = drawn.is_some();
                        let (sheet, preset) = drawn.unwrap_or((COMMON_PROFILE.into(), None));
                        shared.on_screen_press(
                            &sheet,
                            &hit.key,
                            on,
                            preset.as_deref(),
                            hit.is_long(),
                        );
                    }
                }
            });
            Mutex::new(tx)
        });
        let sent = queue
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send((drawn, hit));
        if let Err(e) = sent {
            eprintln!("Patty: could not press from the cheat sheet: {e}");
        }
    }

    thread_local! {
        static UI: RefCell<Vec<Ui>> = const { RefCell::new(Vec::new()) };
        static FRONT_HOOK: Cell<HWINEVENTHOOK> = const { Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) };
        /// Whether a sheet is shown, and so follows the app in front.
        static SHEETS: Cell<bool> = const { Cell::new(false) };
        static RESIZING: super::Resizing = super::Resizing::default();
    }

    /// Hears the app in front while a sheet or the screen of the FM-1 wants it.
    pub fn rewatch() {
        watch_front(SHEETS.get() || super::lcd_hears_front());
    }

    /// `f` gets the window `hwnd`; none while it is being made or closed.
    fn with_ui<R>(hwnd: HWND, f: impl FnOnce(Option<&mut Ui>) -> R) -> R {
        UI.with_borrow_mut(|open| f(open.iter_mut().find(|ui| ui.hwnd == hwnd)))
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn ctx() -> Result<&'static Ctx, String> {
        CTX.get()
            .ok_or_else(|| t("チートシートの準備ができていません").into())
    }

    fn lock(c: &Ctx) -> MutexGuard<'_, Inner> {
        c.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn init(app: &AppHandle, shared: &Arc<Shared>, dir: &std::path::Path) {
        let path = dir.join("float.json");
        let (mut devices, mut images) = float_cache::load(&dir.join("float-cache"));
        {
            let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
            super::place_old_screens(&rt.config.devices, &mut images);
            super::keep_sets_in_use(&rt.config, &mut images);
        }
        // Once: the main window may not draw them for long.
        for key in super::erase_preset_marks(&mut images) {
            float_cache::save(&dir.join("float-cache"), &key, &images[&key]);
        }
        if devices.is_empty() {
            devices = super::config_devices(shared);
        }
        let (settings, unread) = Settings::load(&path);
        *super::SAVING.lock().unwrap_or_else(|p| p.into_inner()) = unread;
        let _ = CTX.set(Ctx {
            app: app.clone(),
            shared: Arc::downgrade(shared),
            path,
            inner: Mutex::new(Inner {
                settings,
                devices,
                generation: super::last_generation(&images),
                images,
                profile: COMMON_PROFILE.into(),
                opening: false,
                wanted: None,
                next: None,
                page_asked: 0,
                opened_fg: None,
            }),
        });
        open_sheet(None);
    }

    pub fn view() -> Option<View> {
        let c = CTX.get()?;
        let s = &lock(c).settings;
        Some(s.into())
    }

    /// Whether there is anything to show for `id` in the profile that is up.
    pub fn has_picture(id: &str) -> bool {
        CTX.get().is_some_and(|c| {
            let inner = lock(c);
            inner.images.contains_key(&inner.picture(id))
        })
    }

    /// Every device, and whether its cheat sheet is out.
    pub fn devices() -> Vec<(Device, bool)> {
        let Some(c) = CTX.get() else { return vec![] };
        let inner = lock(c);
        inner.settings.states(&inner.devices)
    }

    /// Changes the settings and saves them. None when nothing changed.
    fn store(c: &Ctx, f: impl FnOnce(&mut Settings)) -> Option<Settings> {
        let mut unread = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
        let (next, raw) = {
            let mut inner = lock(c);
            let mut next = inner.settings.clone();
            f(&mut next);
            let next = next.sanitized();
            if next == inner.settings {
                return None;
            }
            inner.settings = next.clone();
            // While the settings are locked: what the knob sets after this counts again.
            super::UNSAVED.store(false, Ordering::SeqCst);
            let raw = serde_json::to_vec_pretty(&next);
            (next, raw)
        };
        if super::HELD.load(Ordering::SeqCst) {
            super::UNSAVED.store(true, Ordering::SeqCst);
            return Some(next);
        }
        let saved = raw.map_err(|e| e.to_string()).and_then(|raw| {
            crate::memo::keep_unread(&c.path, &mut unread)?;
            crate::write_atomic(&c.path, &raw)
        });
        if let Err(e) = saved {
            super::UNSAVED.store(true, Ordering::SeqCst);
            eprintln!("Patty: could not save float.json: {e}");
        }
        Some(next)
    }

    /// Writes the settings as they are now, with `SAVING` locked by the caller. False when they could not be written.
    fn write(c: &Ctx, unread: &mut bool) -> bool {
        // Before they are read: what the knob sets after this counts again.
        super::UNSAVED.store(false, Ordering::SeqCst);
        let raw = serde_json::to_vec_pretty(&lock(c).settings);
        let saved = raw.map_err(|e| e.to_string()).and_then(|raw| {
            crate::memo::keep_unread(&c.path, unread)?;
            crate::write_atomic(&c.path, &raw)
        });
        if let Err(e) = &saved {
            super::UNSAVED.store(true, Ordering::SeqCst);
            eprintln!("Patty: could not save float.json: {e}");
        }
        saved.is_ok()
    }

    /// Saves what `set_by_level` changed, and tells the page.
    fn save_turned() {
        let Some(c) = CTX.get() else { return };
        {
            let mut unread = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
            if super::HELD.load(Ordering::SeqCst) {
                return;
            }
            write(c, &mut unread);
        }
        super::tell(&c.app);
    }

    /// Saves at once what is not in the file yet, and with `hold` keeps the file as it is from then on. One that is just
    /// being written is done first.
    fn write_unsaved(hold: bool) -> bool {
        let Some(c) = CTX.get() else { return true };
        let mut unread = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
        if super::UNSAVED.load(Ordering::SeqCst)
            && (super::HELD.load(Ordering::SeqCst) || !write(c, &mut unread))
        {
            return false;
        }
        if hold {
            super::HELD.store(true, Ordering::SeqCst);
        }
        true
    }

    /// Before the file is read, and at the end. False when something could not be saved.
    pub fn flush() -> bool {
        write_unsaved(false)
    }

    /// Before the file is replaced: saves the same, and nothing after it. False when that failed and nothing is held.
    pub fn hold_saves() -> bool {
        write_unsaved(true)
    }

    /// The file was not replaced after all: saves what changed meanwhile.
    pub fn resume_saves() {
        {
            let _saving = super::SAVING.lock().unwrap_or_else(|p| p.into_inner());
            super::HELD.store(false, Ordering::SeqCst);
        }
        flush();
    }

    /// Notes a change of the settings before they are unlocked, so that a save that comes right after it is not left out.
    fn counts(changed: bool) -> bool {
        if changed {
            super::UNSAVED.store(true, Ordering::SeqCst);
        }
        changed
    }

    /// Sets it for the MASTER knob: at once on the screen, and in the file when the knob is still.
    pub fn set_by_level(what: super::Levelled, turn: Glide) -> Result<(), String> {
        /// What is not on the screen yet; a slow screen takes several turns as one.
        static NEXT: Mutex<crate::master::Waiting<super::Levelled>> = Mutex::new(None);
        let next = || NEXT.lock().unwrap_or_else(|p| p.into_inner());
        let c = ctx()?;
        if crate::master::put_after(&mut next(), what, turn) {
            return Ok(());
        }
        let queued = c.app.run_on_main_thread(move || {
            let Some((what, turns)) = NEXT.lock().unwrap_or_else(|p| p.into_inner()).take() else {
                return;
            };
            for turn in turns {
                let changed = match what {
                    super::Levelled::Opacity => {
                        let ids = c.shared.upgrade().map(|s| super::fm1_ids(&s));
                        let ids = ids.unwrap_or_default();
                        let mut inner = lock(c);
                        counts(inner.settings.turn_opacity(&ids, turn))
                    }
                    super::Levelled::Size => resize_on_main(c, turn),
                };
                if changed {
                    refresh_on_main(c);
                    super::save_after_turn(save_turned);
                }
            }
        });
        queued.map_err(|e| {
            next().take();
            tf!("チートシートを変更できませんでした: {e}"; e = e)
        })
    }

    /// Like `store`, and updates the window, the tray and the page.
    fn change(f: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let c = ctx()?;
        if store(c, f).is_some() {
            super::tell(&c.app);
            refresh(c);
        }
        Ok(())
    }

    /// Keeps where new windows opened, or they could change places at the next launch.
    fn keep_places(c: &Ctx, opened: Vec<(String, Place)>) {
        if !opened.is_empty() {
            store(c, |s| {
                for (device, place) in opened {
                    s.places.entry(device).or_insert(place);
                }
            });
        }
    }

    /// `profile` is the one open on the page, when it is turned on there.
    pub fn set_on(on: bool, profile: Option<String>) -> Result<(), String> {
        change(|s| s.on = on)?;
        open_sheet(profile);
        Ok(())
    }

    /// The switch of one device on the page. `profile` is the one open there.
    pub fn set_device(id: &str, on: bool, profile: Option<String>) -> Result<(), String> {
        let c = ctx()?;
        let (was_on, known) = {
            let mut inner = lock(c);
            if !inner.settings.on
                && on
                && let Some(profile) = &profile
            {
                // The first refresh can run before the opening worker.
                inner.profile.clone_from(profile);
            }
            (inner.settings.on, inner.devices.clone())
        };
        change(|s| s.set_device(id, on, &known))?;
        if was_on {
            choose_opening();
        } else {
            open_sheet(profile);
        }
        Ok(())
    }

    pub fn set_devices(devices: Vec<Device>, profiles: Vec<String>) -> Result<(), String> {
        let c = ctx()?;
        // Saved at once: the old form is gone from the file after the first change.
        store(c, |s| s.adopt_old_place(&devices));
        let changed;
        {
            let mut inner = lock(c);
            float_cache::sync(
                &c.path.with_file_name("float-cache"),
                &mut inner.images,
                &devices,
                &profiles,
            );
            changed = inner.devices != devices;
            inner.devices = devices;
            if !inner.opening && !profiles.contains(&inner.profile) {
                inner.profile = COMMON_PROFILE.into();
            }
        }
        if changed {
            super::tell(&c.app);
        }
        refresh(c);
        choose_opening();
        Ok(())
    }

    pub fn set_image(
        device: String,
        profile: String,
        png: Vec<u8>,
        hits: Vec<Hit>,
        screen: Option<Area>,
        drawn_as: Option<String>,
    ) -> Result<(), String> {
        let c = ctx()?;
        {
            let mut inner = lock(c);
            inner.generation += 1;
            let generation = inner.generation;
            let key = (device, profile);
            let image = Image {
                generation,
                png,
                hits,
                screen,
                drawn_as,
            };
            float_cache::save(&c.path.with_file_name("float-cache"), &key, &image);
            inner.images.insert(key, image);
            inner.show_next();
        }
        refresh(c);
        Ok(())
    }

    fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
        if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
            eprintln!("Patty: could not start {name}: {e}");
        }
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn foreground_is_own_process() -> bool {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid == std::process::id()
    }

    fn external_app_foreground_hwnd() -> Option<isize> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        if is_shell_tray_class(&window_class_name(hwnd)) {
            return None;
        }
        Some(hwnd.0 as isize)
    }

    /// The main window is in front with this profile open: the sheets show what is being edited, until
    /// another app comes to the front. What the device runs is not changed by it.
    pub fn show_open_profile(profile: String) -> Result<(), String> {
        let c = ctx()?;
        {
            let mut inner = lock(c);
            inner.page_asked += 1;
            inner.next = Some(profile);
            inner.show_next();
        }
        refresh(c);
        Ok(())
    }

    /// Starts with the profile selected on the page, if supplied.
    fn open_sheet(wanted: Option<String>) {
        let Some(c) = CTX.get() else { return };
        // From the tray menu the shell or Patty is in front: take the app behind it, which gets the
        // focus back when the menu closes.
        let fg = external_app_foreground_hwnd().or_else(|| {
            wanted
                .is_none()
                .then(crate::memo::external_foreground_window)
                .flatten()
                .map(|hwnd| hwnd.0 as isize)
        });
        {
            let mut inner = lock(c);
            inner.opening = inner.settings.on;
            inner.wanted = wanted;
            inner.opened_fg = inner.settings.on.then_some(fg).flatten();
        }
        choose_opening();
    }

    /// Picks the first picture; again when the devices arrive or another one is chosen.
    fn choose_opening() {
        let Some(c) = CTX.get() else { return };
        if !lock(c).opening {
            return;
        }
        spawn("patty-float-open", move || {
            let front = (!foreground_is_own_process())
                .then(crate::menus::frontmost_app)
                .flatten();
            let Some(shared) = c.shared.upgrade() else {
                return;
            };
            let (devices, wanted, last) = {
                let inner = lock(c);
                (
                    inner.shown_devices(),
                    inner.wanted.clone(),
                    inner.profile.clone(),
                )
            };
            let profile = {
                let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
                let own = front
                    .as_deref()
                    .and_then(|name| rt.config.profile_for_app(name))
                    .map(|p| p.id.as_str());
                opening_profile(&rt.config, wanted.as_deref().or(own), &last, &devices)
            };
            {
                let mut inner = lock(c);
                if !inner.opening {
                    return;
                }
                inner.profile = profile;
            }
            refresh(c);
        });
    }

    /// Finds the profile of the app in front the same way a pressed control does, off the main thread.
    /// Patty itself coming to the front changes nothing here; the page tells its profile (`show_open_profile`).
    fn follow_front_app(delay: Duration) {
        let Some(c) = CTX.get() else { return };
        let page_asked = {
            let inner = lock(c);
            if !inner.settings.on {
                return;
            }
            inner.page_asked
        };
        spawn("patty-float-front", move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            if foreground_is_own_process() {
                return;
            }
            let fg_hwnd = unsafe { GetForegroundWindow() };
            if fg_hwnd.0.is_null() {
                return;
            }
            let class_name = window_class_name(fg_hwnd);
            {
                let inner = lock(c);
                if should_ignore_foreground_switch(
                    inner.opening,
                    inner.opened_fg,
                    fg_hwnd.0 as isize,
                    &class_name,
                ) {
                    return;
                }
            }
            // The switch is seen sooner than the cache of `frontmost_app` runs out.
            let Some(front) = crate::menus::frontmost_app_now() else {
                return;
            };
            let Some(shared) = c.shared.upgrade() else {
                return;
            };
            let profile = {
                let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
                front_profile(&rt.config, &front)
            };
            {
                let mut inner = lock(c);
                if inner.page_asked != page_asked {
                    return; // the page came to the front meanwhile
                }
                inner.opening = false;
                inner.opened_fg = None;
                // Its picture is still being drawn: the sheets stay until then instead of closing.
                if inner.next.as_ref() != Some(&profile) {
                    inner.next = None;
                    inner.profile = profile;
                }
            }
            refresh(c);
        });
    }

    /// The main window came to the front: the two belong together, so this follows right behind.
    pub fn raise_with_main(main: tauri::Window) {
        let Some(c) = CTX.get() else { return };
        let queued = c.app.run_on_main_thread(move || {
            let Ok(main) = main.hwnd() else { return };
            let below: Vec<HWND> = UI.with(|slot| {
                slot.try_borrow().map_or_else(
                    |_| Vec::new(),
                    |open| {
                        open.iter()
                            .filter(|ui| !ui.front)
                            .map(|ui| ui.hwnd)
                            .collect()
                    },
                )
            });
            for hwnd in below {
                set_z_order(hwnd, HWND(main.0));
            }
        });
        if let Err(e) = queued {
            eprintln!("Patty: could not raise the cheat sheet: {e}");
        }
    }

    /// The FM-1 shows something else on its screen: only that is drawn again.
    pub fn screen_changed() {
        let Some(c) = CTX.get() else { return };
        let on = |c: &Ctx| {
            let settings = &lock(c).settings;
            settings.on && settings.screen
        };
        if !on(c) {
            return;
        }
        let queued = c.app.run_on_main_thread(move || {
            let on = on(c);
            let jobs: Vec<PaintJob> = UI.with_borrow_mut(|open| {
                (open.iter_mut())
                    .filter_map(|ui| ui.light(on).then(|| ui.paint_job()).flatten())
                    .collect()
            });
            for job in &jobs {
                paint_layered(job);
            }
        });
        if let Err(e) = queued {
            eprintln!("Patty: could not show the screen on the cheat sheet: {e}");
        }
    }

    fn refresh(c: &'static Ctx) {
        if let Err(e) = c.app.run_on_main_thread(move || refresh_on_main(c)) {
            eprintln!("Patty: could not update the floating picture: {e}");
        }
    }

    fn monitor_work_areas() -> (Vec<WinRect>, WinRect) {
        struct Collect {
            works: Vec<WinRect>,
            primary: Option<WinRect>,
        }
        unsafe extern "system" fn enum_proc(
            hmon: HMONITOR,
            _hdc: HDC,
            _rc: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
                let r = WinRect {
                    left: info.rcWork.left,
                    top: info.rcWork.top,
                    right: info.rcWork.right,
                    bottom: info.rcWork.bottom,
                };
                let data = unsafe { &mut *(lparam.0 as *mut Collect) };
                if (info.dwFlags & MONITORINFOF_PRIMARY) != 0 {
                    data.primary = Some(r);
                }
                data.works.push(r);
            }
            BOOL(1)
        }
        let mut collect = Collect {
            works: Vec::new(),
            primary: None,
        };
        let lparam = LPARAM(&mut collect as *mut Collect as isize);
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(enum_proc), lparam) };
        let primary = collect
            .primary
            .or_else(|| collect.works.first().copied())
            .unwrap_or(WinRect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            });
        (collect.works, primary)
    }

    fn window_scale(hwnd: HWND) -> f64 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 }
    }

    /// `width`, in the dots of the screen that the window is on, within the limits for its picture.
    fn fit_width(hwnd: HWND, width: f64, height: f64) -> f64 {
        let scale = window_scale(hwnd);
        let (min, max) = width_limits(height);
        width.clamp(min * scale, max * scale)
    }

    fn register_class() {
        CLASS_REGISTERED.get_or_init(|| {
            let class_w = wide(CLASS_NAME);
            let hinst = unsafe { GetModuleHandleW(None) }
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default();
            let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst,
                hCursor: cursor,
                lpszClassName: PCWSTR(class_w.as_ptr()),
                ..Default::default()
            };
            let _ = unsafe { RegisterClassExW(&wc) };
        });
    }

    unsafe extern "system" fn foreground_hook(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if SHEETS.get() {
            follow_front_app(Duration::from_millis(40));
        }
        if super::lcd_hears_front() {
            crate::lcd::front_changed();
        }
    }

    /// Follow the front app even while every sheet is waiting for its picture.
    fn watch_front(watch: bool) {
        FRONT_HOOK.with(|slot| {
            let hook = slot.get();
            if watch && hook.is_invalid() {
                slot.set(unsafe {
                    SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        None,
                        Some(foreground_hook),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                });
            } else if !watch && !hook.is_invalid() {
                let _ = unsafe { UnhookWinEvent(hook) };
                slot.set(HWINEVENTHOOK::default());
            }
        });
    }

    fn open_window(device: String) -> Option<Ui> {
        register_class();
        let class_w = wide(CLASS_NAME);
        let title_w = wide("Patty");
        let hinst = unsafe { GetModuleHandleW(None) }
            .map(|m| HINSTANCE(m.0))
            .unwrap_or_default();
        let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP,
                0,
                0,
                520,
                320,
                None,
                None,
                Some(hinst),
                None,
            )
        }
        .ok()?;
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Some(Ui {
            device,
            hwnd,
            shown: None,
            decoded: None,
            scaled: Rc::default(),
            hits: Vec::new(),
            drawn: (COMMON_PROFILE.to_string(), None),
            screen: None,
            lit: None,
            buttons: false,
            pressed: None,
            waiting: None,
            released: None,
            over: None,
            ratio: 0.6,
            width: 520,
            height: 312,
            x: 40,
            y: 40,
            opacity: 80,
            front: true,
            hovered: false,
            tracking_leave: false,
            drag: None,
        })
    }

    fn close_window(ui: &mut Ui) {
        ui.let_go();
        if !ui.hwnd.is_invalid() {
            let _ = unsafe { KillTimer(Some(ui.hwnd), DRAG_TIMER_ID) };
            let _ = unsafe { KillTimer(Some(ui.hwnd), RELEASED_TIMER_ID) };
            let _ = unsafe { DestroyWindow(ui.hwnd) };
            ui.hwnd = HWND::default();
        }
    }

    fn set_z_order(hwnd: HWND, after: HWND) {
        let moved = unsafe {
            SetWindowPos(
                hwnd,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
        if let Err(e) = moved {
            eprintln!("Patty: could not reorder the cheat sheet: {e}");
        }
    }

    /// Windows keeps a window that is never active below the others when it is clicked; going
    /// through the topmost ones brings it above them.
    fn raise(hwnd: HWND, front: bool) {
        set_z_order(hwnd, HWND_TOPMOST);
        if !front {
            set_z_order(hwnd, HWND_NOTOPMOST);
        }
    }

    fn paint_layered(job: &PaintJob) {
        let w = job.width.max(1) as u32;
        let h = job.height.max(1) as u32;
        let mut bgra = (job.scaled.borrow_mut())
            .get(&job.decoded, job.screen.as_ref(), w, h)
            .to_vec();
        if job.draw_grip {
            draw_grip(&mut bgra, w, h, window_scale(job.hwnd), job.opacity);
        }
        if let Some(hit) = &job.over {
            shade_hit(&mut bgra, w, h, hit, SHADE_OVER);
        }
        if let Some(hit) = &job.pressed {
            shade_hit(&mut bgra, w, h, hit, SHADE_PRESSED);
        }

        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.is_invalid() {
                return;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem_dc);
                return;
            };
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
            }
            let old = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
            let pt_dst = POINT { x: job.x, y: job.y };
            let pt_src = POINT { x: 0, y: 0 };
            let size = SIZE {
                cx: w as i32,
                cy: h as i32,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: opacity_to_alpha(job.opacity),
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                job.hwnd,
                None,
                Some(&pt_dst),
                Some(&size),
                Some(mem_dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            let _ = DeleteDC(mem_dc);
        }
    }

    struct NewSheet {
        png: Vec<u8>,
        hits: Vec<Hit>,
        screen: Option<Area>,
        drawn: Drawn,
    }

    struct Sheet {
        device: String,
        generation: u64,
        /// Only when the window does not show it yet.
        new: Option<NewSheet>,
    }

    /// Makes the sheets of the FM-1 that are out wider or narrower by a turn of the knob. False when none is.
    fn resize_on_main(c: &Ctx, turn: Glide) -> bool {
        let Some(shared) = c.shared.upgrade() else {
            return false;
        };
        let ids = super::fm1_ids(&shared);
        let (works, primary) = monitor_work_areas();
        let places: Vec<(String, Place)> = UI.with_borrow(|open| {
            open.iter()
                // Not while the mouse has it, nor before it was drawn.
                .filter(|ui| ids.contains(&ui.device) && ui.drag.is_none() && ui.decoded.is_some())
                .map(|ui| {
                    let (left, top) = (f64::from(ui.x), f64::from(ui.y));
                    let now = (
                        (left, left + f64::from(ui.width)),
                        (top, top + f64::from(ui.height)),
                    );
                    // The screen that has the middle of it, or some of it.
                    let middle = WinRect {
                        left: ui.x + ui.width / 2,
                        top: ui.y + ui.height / 2,
                        right: ui.x + ui.width / 2 + 1,
                        bottom: ui.y + ui.height / 2 + 1,
                    };
                    let whole = WinRect {
                        left: ui.x,
                        top: ui.y,
                        right: ui.x + ui.width,
                        bottom: ui.y + ui.height,
                    };
                    let on = |r: WinRect| {
                        (works.iter().copied()).find(|w| {
                            w.left < r.right
                                && r.left < w.right
                                && w.top < r.bottom
                                && r.top < w.bottom
                        })
                    };
                    let room = on(middle).or_else(|| on(whole)).unwrap_or(primary);
                    let across = (f64::from(room.left), f64::from(room.right));
                    let down = (f64::from(room.top), f64::from(room.bottom));
                    let size = (across.1 - across.0, down.1 - down.0);
                    let scale = window_scale(ui.hwnd);
                    let width =
                        super::level_after(&ui.device, f64::from(ui.width), turn, |level| {
                            super::width_at(level, ui.ratio, scale, size)
                        });
                    let sheet = (width, width * ui.ratio);
                    let against = super::AGAINST * scale;
                    let (x, top) =
                        RESIZING.with(|r| r.grow(&ui.device, now, sheet, (across, down), against));
                    let place = Place { x, top, width };
                    (ui.device.clone(), place)
                })
                .collect()
        });
        keep_resized(c, places)
    }

    /// False when that is where they are already.
    fn keep_resized(c: &Ctx, places: Vec<(String, Place)>) -> bool {
        let mut inner = lock(c);
        let mut changed = false;
        for (device, place) in places {
            changed |= inner.settings.places.insert(device, place) != Some(place);
        }
        counts(changed)
    }

    fn refresh_on_main(c: &'static Ctx) {
        let drawn: HashMap<String, u64> = UI.with_borrow(|open| {
            open.iter()
                .filter_map(|ui| Some((ui.device.clone(), ui.shown?)))
                .collect()
        });
        let (settings, shown, sheets) = {
            let inner = lock(c);
            let sheet = |device: String| {
                let key = inner.picture(&device);
                let img = inner.images.get(&key)?;
                Some(Sheet {
                    new: (drawn.get(&device) != Some(&img.generation)).then(|| NewSheet {
                        png: img.png.clone(),
                        hits: img.hits.clone(),
                        screen: img.screen,
                        drawn: (key.1, img.drawn_as.clone()),
                    }),
                    generation: img.generation,
                    device,
                })
            };
            let devices = if inner.settings.on {
                inner.shown_devices()
            } else {
                Vec::new()
            };
            let sheets: Vec<Sheet> = devices.iter().cloned().filter_map(sheet).collect();
            (inner.settings.clone(), devices, sheets)
        };
        SHEETS.set(!shown.is_empty());
        watch_front(SHEETS.get() || super::lcd_hears_front());
        let gone: Vec<Ui> = UI.with_borrow_mut(|open| {
            open.extract_if(.., |ui| !sheets.iter().any(|s| s.device == ui.device))
                .collect()
        });
        for mut ui in gone {
            close_window(&mut ui);
        }
        if sheets.is_empty() {
            return;
        }
        let (works, primary) = monitor_work_areas();
        let mut opened = Vec::new();
        for sheet in sheets {
            let saved = settings
                .place_of_another(&sheet.device, &shown)
                .map(|p| WinRect {
                    left: p.x as i32,
                    top: p.top as i32,
                    right: (p.x + p.width) as i32,
                    bottom: (p.top + p.width * HEIGHT_GUESS) as i32,
                });
            opened.extend(show(sheet, saved, &settings, &works, primary));
        }
        keep_places(c, opened);
    }

    fn decode(png: &[u8]) -> Option<image::RgbaImage> {
        match image::load_from_memory(png) {
            Ok(img) => Some(img.to_rgba8()).filter(|i| i.width() > 0 && i.height() > 0),
            Err(e) => {
                eprintln!("Patty: could not decode float PNG: {e}");
                None
            }
        }
    }

    /// Returns where the window opened when it had no place yet.
    fn show(
        sheet: Sheet,
        // Where another device is going to be, when its window is not open yet.
        saved_neighbour: Option<WinRect>,
        settings: &Settings,
        works: &[WinRect],
        primary: WinRect,
    ) -> Option<(String, Place)> {
        let Sheet {
            device,
            generation,
            new,
        } = sheet;
        let decoded = match new {
            Some(NewSheet {
                png,
                hits,
                screen,
                drawn,
            }) => Some((Arc::new(decode(&png)?), hits, screen, drawn)),
            None => None,
        };
        let opened = !UI.with_borrow(|open| open.iter().any(|ui| ui.device == device));
        if opened {
            let Some(ui) = open_window(device.clone()) else {
                eprintln!("Patty: could not open the cheat sheet window");
                return None;
            };
            UI.with_borrow_mut(|open| open.push(ui));
        }
        let actions = UI.with_borrow_mut(|open| {
            let neighbour = open
                .iter()
                .find(|ui| ui.device != device)
                .map(|ui| WinRect {
                    left: ui.x,
                    top: ui.y,
                    right: ui.x + ui.width,
                    bottom: ui.y + ui.height,
                })
                .or(saved_neighbour);
            let ui = open.iter_mut().find(|ui| ui.device == device)?;
            let look = |ui: &Ui| (ui.x, ui.y, ui.width, ui.height, ui.opacity, ui.buttons);
            let before = look(ui);
            let redrawn = decoded.is_some();
            if let Some((rgba, hits, screen, drawn)) = decoded {
                ui.ratio = f64::from(rgba.height()) / f64::from(rgba.width());
                ui.decoded = Some(rgba);
                ui.hits = hits;
                ui.over = None;
                // What it would turn is not in the picture any more.
                // The window can still be moved by it.
                if ui.waiting.is_some() {
                    ui.pressed = None;
                }
                for hit in ui.pressed.iter_mut().chain(&mut ui.released) {
                    *hit = super::moved_with(hit, &ui.hits);
                }
                ui.drawn = drawn;
                ui.screen = screen;
                ui.shown = Some(generation);
            }
            if ui.drag.is_none() {
                let place = settings.places.get(&device);
                // Without a place it stays where it opened: the other window may have been moved since.
                let width = match place {
                    Some(p) => p.width,
                    None if opened => WIDTH_FIRST * window_scale(ui.hwnd),
                    None => f64::from(ui.width),
                };
                let w = fit_width(ui.hwnd, width, ui.ratio).round() as i32;
                let h = (f64::from(w) * ui.ratio).round().max(1.0) as i32;
                let at = match place {
                    Some(p) => Some((p.x, p.top)),
                    None if opened => neighbour.and_then(|n| place_beside(n, w, h, works)),
                    None => Some((f64::from(ui.x), f64::from(ui.y))),
                };
                let (x, y) = place_window(at.map(|a| a.0), at.map(|a| a.1), w, h, works, primary);
                ui.width = w;
                ui.height = h;
                ui.x = x;
                ui.y = y;
            }
            ui.opacity = settings.opacity_of(&ui.device);
            let mut let_go = false;
            if ui.buttons != settings.buttons {
                ui.buttons = settings.buttons;
                if !ui.buttons {
                    let waited = ui.waiting.is_some();
                    let_go = ui.let_go().is_some() || waited;
                    ui.released = None;
                    ui.over = None;
                    let _ = unsafe { KillTimer(Some(ui.hwnd), RELEASED_TIMER_ID) };
                }
            }
            let front_changed = ui.front != settings.front;
            ui.front = settings.front;
            let relit = ui.light(settings.screen);
            let changed = opened || redrawn || relit || look(ui) != before;
            let job = if changed { ui.paint_job() } else { None };
            let new_place = (opened && !settings.places.contains_key(&device)).then(|| Place {
                x: f64::from(ui.x),
                top: f64::from(ui.y),
                width: f64::from(ui.width),
            });
            Some((ui.hwnd, let_go, front_changed, ui.front, job, new_place))
        });

        if let Some((hwnd, let_go, front_changed, front, job, new_place)) = actions {
            // Sends WM_CAPTURECHANGED at once, which looks at the open windows too.
            if let_go {
                let _ = unsafe { ReleaseCapture() };
            }
            // Not on every refresh: that would lift it over the window being used.
            if front || front_changed {
                raise(hwnd, front);
            }
            if let Some(job) = job {
                paint_layered(&job);
            }
            return new_place.map(|p| (device, p));
        }
        None
    }

    fn is_in_corner(hwnd: HWND, screen_pt: POINT) -> bool {
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
            return false;
        }
        let width = f64::from(rc.right - rc.left);
        let corner = corner_size(width, CORNER, window_scale(hwnd)).round() as i32;
        screen_pt.x >= rc.right - corner && screen_pt.y >= rc.bottom - corner
    }

    fn show_context_menu(hwnd: HWND) {
        let Some(c) = CTX.get() else { return };
        let (settings, devices) = {
            let inner = lock(c);
            (inner.settings.clone(), inner.devices.clone())
        };
        let shown = settings.shown(&devices);
        let Some(device) = with_ui(hwnd, |slot| slot.map(|ui| ui.device.clone())) else {
            return;
        };
        let opacity = settings.opacity_of(&device);
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        let has_screen = crate::lcd::offered()
            && with_ui(hwnd, |slot| slot.is_some_and(|ui| ui.screen.is_some()));
        let mut sub_menu = None;
        unsafe {
            if devices.len() > 1 {
                for (i, d) in devices.iter().enumerate() {
                    let label = wide(&d.name);
                    let flags = MF_STRING
                        | if shown.contains(&d.id) {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    let _ = AppendMenuW(
                        menu,
                        flags,
                        (CMD_DEVICE_BASE as usize) + i,
                        PCWSTR(label.as_ptr()),
                    );
                }
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            if let Ok(sub) = CreatePopupMenu() {
                for v in (OPACITY_MIN..=OPACITY_MAX).rev().step_by(10) {
                    let label = wide(&format!("{v}%"));
                    let flags = MF_STRING
                        | if v == super::opacity_in_menu(opacity) {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    let _ = AppendMenuW(
                        sub,
                        flags,
                        (CMD_OPACITY_BASE + u32::from(v)) as usize,
                        PCWSTR(label.as_ptr()),
                    );
                }
                let parent_label = wide(t("不透明度"));
                let _ = AppendMenuW(
                    menu,
                    MF_POPUP,
                    sub.0 as usize,
                    PCWSTR(parent_label.as_ptr()),
                );
                sub_menu = Some(sub);
            }
            let front_label = wide(t("常に最前面に表示"));
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if settings.front {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                CMD_FRONT as usize,
                PCWSTR(front_label.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let buttons_label = wide(t("クリックでアクションを動作させる"));
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if settings.buttons {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                CMD_BUTTONS as usize,
                PCWSTR(buttons_label.as_ptr()),
            );
            if has_screen {
                let screen_label = wide(t("ディスプレイをオン"));
                let _ = AppendMenuW(
                    menu,
                    MF_STRING
                        | if settings.screen {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        },
                    CMD_SCREEN as usize,
                    PCWSTR(screen_label.as_ptr()),
                );
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let hide_label = wide(t("隠す"));
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_HIDE as usize,
                PCWSTR(hide_label.as_ptr()),
            );
        }
        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        let prev_fg = unsafe { GetForegroundWindow() };
        let _ = unsafe { SetForegroundWindow(hwnd) };
        let cmd = unsafe {
            TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0,
                pt.x,
                pt.y,
                hwnd,
                None,
            )
        }
        .0 as u32;
        // A pad can close this window while the menu is open.
        if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
        }
        if !prev_fg.0.is_null() && prev_fg != hwnd && unsafe { IsWindow(Some(prev_fg)) }.as_bool() {
            {
                let mut inner = lock(c);
                if inner.opening {
                    inner.opened_fg = Some(prev_fg.0 as isize);
                }
            }
            let _ = unsafe { SetForegroundWindow(prev_fg) };
        }
        if let Some(sub) = sub_menu {
            // Destroying the parent menu also destroys attached submenus; avoid double-free.
            let _ = sub;
        }
        let _ = unsafe { DestroyMenu(menu) };

        if let Some(action) = decode_menu_cmd(cmd, devices.len()) {
            match action {
                MenuAction::Device(i) => {
                    if let Some(dev) = devices.get(i) {
                        let id = dev.id.clone();
                        let _ = change(|s| s.toggle_device(&id, &devices));
                        choose_opening();
                    }
                }
                MenuAction::Opacity(v) => {
                    let _ = change(|s| s.set_opacity(&device, v));
                }
                MenuAction::ToggleButtons => {
                    let _ = change(|s| s.buttons = !s.buttons);
                }
                MenuAction::ToggleScreen => {
                    let _ = change(|s| s.screen = !s.screen);
                }
                MenuAction::ToggleFront => {
                    let _ = change(|s| s.front = !s.front);
                }
                MenuAction::Hide => {
                    let _ = set_on(false, None);
                }
            }
        }
    }

    pub(super) fn primary_mouse_button_down() -> bool {
        let vk = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        (unsafe { GetAsyncKeyState(i32::from(vk.0)) }) < 0
    }

    fn finish_drag(hwnd: HWND) {
        let _ = unsafe { KillTimer(Some(hwnd), DRAG_TIMER_ID) };
        let finished = with_ui(hwnd, |slot| {
            let ui = slot?;
            let from = ui.drag.take()?.start_rect;
            // As on macOS: a click that moved nothing keeps no place.
            if (from.left, from.top, from.right - from.left) == (ui.x, ui.y, ui.width) {
                return None;
            }
            Some((ui.device.clone(), ui.x, ui.y, ui.width))
        });
        if let Some((device, x, y, width)) = finished {
            let place = Place {
                x: f64::from(x),
                top: f64::from(y),
                width: f64::from(width),
            };
            let _ = change(|s| {
                s.places.insert(device, place);
            });
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                let cursor_id = if is_in_corner(hwnd, pt) {
                    IDC_SIZENWSE
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = unsafe { LoadCursorW(None, cursor_id) } {
                    unsafe { SetCursor(Some(cur)) };
                }
                LRESULT(1)
            }
            WM_MOUSEMOVE => {
                enum MoveAction {
                    None,
                    EndDrag,
                    Move(i32, i32),
                    Paint(PaintJob),
                    Hover {
                        need_track: bool,
                        paint: Option<PaintJob>,
                    },
                }
                let mut pt = POINT::default();
                let has_cursor = unsafe { GetCursorPos(&mut pt) }.is_ok();
                let dragged = with_ui(hwnd, |slot| {
                    let ui = slot?;
                    if !has_cursor || (wparam.0 & 0x0001) == 0 || !ui.left_knob(pt) {
                        return None;
                    }
                    ui.drag = Some(ui.waiting.take()?.drag);
                    ui.pressed = None;
                    ui.over = None;
                    Some(ui.paint_job())
                });
                if let Some(job) = dragged {
                    // From here on it is the move of any other place on the picture.
                    let _ = unsafe { ReleaseCapture() };
                    let _ = unsafe { SetTimer(Some(hwnd), DRAG_TIMER_ID, 16, None) };
                    if let Some(job) = job {
                        paint_layered(&job);
                    }
                }
                let action = with_ui(hwnd, |slot| {
                    let Some(ui) = slot else {
                        return MoveAction::None;
                    };
                    if ui.drag.is_some() && (wparam.0 & 0x0001) == 0 {
                        return MoveAction::EndDrag;
                    }
                    if let Some(drag) = ui.drag {
                        if !has_cursor {
                            return MoveAction::None;
                        }
                        let dx = pt.x - drag.start_cursor.x;
                        let dy = pt.y - drag.start_cursor.y;
                        return match drag.kind {
                            DragKind::Move => {
                                ui.x = drag.start_rect.left + dx;
                                ui.y = drag.start_rect.top + dy;
                                MoveAction::Move(ui.x, ui.y)
                            }
                            DragKind::Resize => {
                                let start_w =
                                    f64::from(drag.start_rect.right - drag.start_rect.left);
                                let new_w = fit_width(ui.hwnd, start_w + f64::from(dx), ui.ratio);
                                let new_h = (new_w * ui.ratio).round().max(1.0);
                                ui.x = drag.start_rect.left;
                                ui.y = drag.start_rect.top;
                                ui.width = new_w.round() as i32;
                                ui.height = new_h as i32;
                                ui.paint_job().map_or(MoveAction::None, MoveAction::Paint)
                            }
                        };
                    }
                    let need_track = !ui.tracking_leave;
                    let entered = !ui.hovered;
                    ui.hovered = true;
                    let over = if ui.pressed.is_some() {
                        ui.over.clone()
                    } else if has_cursor && !is_in_corner(hwnd, pt) {
                        (ui.hit_at(pt)).filter(|_| ui.buttons)
                    } else {
                        None
                    };
                    let moved = ui.over != over;
                    ui.over = over;
                    let paint = if entered || moved {
                        ui.paint_job()
                    } else {
                        None
                    };
                    MoveAction::Hover { need_track, paint }
                });
                match action {
                    MoveAction::None => {}
                    MoveAction::EndDrag => finish_drag(hwnd),
                    MoveAction::Move(x, y) => {
                        let _ = unsafe {
                            SetWindowPos(
                                hwnd,
                                None,
                                x,
                                y,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            )
                        };
                    }
                    MoveAction::Paint(job) => paint_layered(&job),
                    MoveAction::Hover { need_track, paint } => {
                        if need_track {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                                with_ui(hwnd, |slot| {
                                    if let Some(ui) = slot {
                                        ui.tracking_leave = true;
                                    }
                                });
                            }
                        }
                        if let Some(job) = paint {
                            paint_layered(&job);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let job = with_ui(hwnd, |slot| {
                    let ui = slot?;
                    ui.tracking_leave = false;
                    ui.over = None;
                    if ui.hovered {
                        ui.hovered = false;
                        return ui.paint_job();
                    }
                    None
                });
                if let Some(job) = job {
                    paint_layered(&job);
                }
                LRESULT(0)
            }
            // A click of an action that lands here would run the control under it, over and over.
            WM_LBUTTONDOWN
                if unsafe { GetMessageExtraInfo() }.0 as i64 == crate::sender::OWN_EVENT_MARK =>
            {
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let front = with_ui(hwnd, |slot| slot.map(|ui| ui.front));
                if let Some(front) = front {
                    if !front {
                        raise(hwnd, front);
                    }
                    let mut pt = POINT::default();
                    let mut rc = RECT::default();
                    if unsafe { GetCursorPos(&mut pt) }.is_ok()
                        && unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok()
                    {
                        let kind = if is_in_corner(hwnd, pt) {
                            DragKind::Resize
                        } else {
                            DragKind::Move
                        };
                        let extra = unsafe { GetMessageExtraInfo() }.0 as usize;
                        let drag = DragState {
                            kind,
                            start_cursor: pt,
                            start_rect: rc,
                            trust_async_key: !is_pen_or_touch_extra_info(extra),
                            saw_async_down: primary_mouse_button_down(),
                        };
                        if matches!(kind, DragKind::Move) {
                            let pressed_job = with_ui(hwnd, |slot| {
                                let ui = slot?;
                                let hit = ui.hit_at(pt)?;
                                let drawn = ui.drawn.clone();
                                if hit.turns_knob() {
                                    ui.waiting = Some(Waiting { drawn, drag });
                                } else {
                                    press(Some(drawn), hit.clone());
                                }
                                // Pressed without moving there first, as by touch.
                                ui.over = ui.over.take().filter(|over| *over == hit);
                                ui.pressed = Some(hit);
                                ui.released = None;
                                ui.paint_job()
                            });
                            if let Some(job) = pressed_job {
                                unsafe {
                                    SetCapture(hwnd);
                                }
                                paint_layered(&job);
                                return LRESULT(0);
                            }
                        }
                        let started = with_ui(hwnd, |slot| {
                            let Some(ui) = slot else {
                                return false;
                            };
                            ui.drag = Some(drag);
                            true
                        });
                        if started {
                            let _ = unsafe { SetTimer(Some(hwnd), DRAG_TIMER_ID, 16, None) };
                        }
                    }
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == RELEASED_TIMER_ID {
                    let _ = unsafe { KillTimer(Some(hwnd), RELEASED_TIMER_ID) };
                    let job = with_ui(hwnd, |slot| {
                        let ui = slot?;
                        ui.released.take()?;
                        ui.paint_job()
                    });
                    if let Some(job) = job {
                        paint_layered(&job);
                    }
                    return LRESULT(0);
                }
                if wparam.0 == DRAG_TIMER_ID {
                    let async_down = primary_mouse_button_down();
                    let end_now = with_ui(hwnd, |slot| {
                        let Some(ui) = slot else {
                            return true;
                        };
                        let Some(drag) = ui.drag.as_mut() else {
                            return true;
                        };
                        if async_down {
                            drag.saw_async_down = true;
                        }
                        should_end_drag_on_timer(
                            drag.trust_async_key,
                            drag.saw_async_down,
                            async_down,
                        )
                    });
                    if end_now {
                        finish_drag(hwnd);
                        return LRESULT(0);
                    }
                    enum TickAction {
                        None,
                        Move(i32, i32),
                        Paint(Box<PaintJob>),
                    }
                    let mut pt = POINT::default();
                    if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                        let action = with_ui(hwnd, |slot| {
                            let Some(ui) = slot else {
                                return TickAction::None;
                            };
                            let Some(drag) = ui.drag else {
                                return TickAction::None;
                            };
                            let dx = pt.x - drag.start_cursor.x;
                            let dy = pt.y - drag.start_cursor.y;
                            match drag.kind {
                                DragKind::Move => {
                                    let nx = drag.start_rect.left + dx;
                                    let ny = drag.start_rect.top + dy;
                                    if nx == ui.x && ny == ui.y {
                                        return TickAction::None;
                                    }
                                    ui.x = nx;
                                    ui.y = ny;
                                    TickAction::Move(nx, ny)
                                }
                                DragKind::Resize => {
                                    let start_w =
                                        f64::from(drag.start_rect.right - drag.start_rect.left);
                                    let new_w =
                                        fit_width(ui.hwnd, start_w + f64::from(dx), ui.ratio);
                                    let nw = new_w.round() as i32;
                                    let nh = (new_w * ui.ratio).round().max(1.0) as i32;
                                    if nw == ui.width && nh == ui.height {
                                        return TickAction::None;
                                    }
                                    ui.x = drag.start_rect.left;
                                    ui.y = drag.start_rect.top;
                                    ui.width = nw;
                                    ui.height = nh;
                                    ui.paint_job().map_or(TickAction::None, |job| {
                                        TickAction::Paint(Box::new(job))
                                    })
                                }
                            }
                        });
                        match action {
                            TickAction::None => {}
                            TickAction::Move(x, y) => {
                                let _ = unsafe {
                                    SetWindowPos(
                                        hwnd,
                                        None,
                                        x,
                                        y,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                                    )
                                };
                            }
                            TickAction::Paint(job) => paint_layered(&job),
                        }
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED => {
                // The picture has changed under a knob that waited: nothing to turn, only to let go of.
                let changed = with_ui(hwnd, |slot| {
                    slot.is_some_and(|ui| ui.pressed.is_none() && ui.waiting.take().is_some())
                });
                if changed {
                    if msg != WM_CAPTURECHANGED {
                        let _ = unsafe { ReleaseCapture() };
                    }
                    return LRESULT(0);
                }
                let release_job = with_ui(hwnd, |slot| {
                    let ui = slot?;
                    let mut pt = POINT::default();
                    if msg == WM_LBUTTONUP
                        && unsafe { GetCursorPos(&mut pt) }.is_ok()
                        && !ui.left_knob(pt)
                        && let (Some(waiting), Some(hit)) = (ui.waiting.take(), &ui.pressed)
                    {
                        press(Some(waiting.drawn), hit.clone());
                    }
                    ui.released = Some(ui.let_go()?);
                    // Again for a quick second click: the time starts over.
                    unsafe { SetTimer(Some(hwnd), RELEASED_TIMER_ID, SHADE_AFTER_MS, None) };
                    ui.paint_job()
                });
                if let Some(job) = release_job {
                    if msg != WM_CAPTURECHANGED {
                        let _ = unsafe { ReleaseCapture() };
                    }
                    paint_layered(&job);
                } else if msg != WM_CAPTURECHANGED {
                    finish_drag(hwnd);
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                show_context_menu(hwnd);
                LRESULT(0)
            }
            WM_CONTEXTMENU => LRESULT(0),
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::win_math::{
        CMD_BUTTONS, CMD_DEVICE_BASE, CMD_FRONT, CMD_HIDE, CMD_OPACITY_BASE, CMD_SCREEN,
        MenuAction, Scaled, WinRect, decode_menu_cmd, draw_grip, is_pen_or_touch_extra_info,
        opacity_to_alpha, overlaps_work_area, place_beside, place_window, put_screen,
        rgba_to_premultiplied_bgra, shade_hit, should_end_drag_on_timer,
        should_ignore_foreground_switch,
    };
    use super::*;
    use crate::lcd::draw::Canvas;

    #[test]
    fn the_shade_of_a_press_goes_to_where_the_next_picture_has_the_control() {
        let hit = |key: &str, x: f64, half| Hit {
            key: key.into(),
            x,
            y: 0.5,
            w: 0.1,
            h: 0.1,
            r: 0.01,
            half,
            light: false,
            over_knob: false,
        };
        let new = [
            hit("fm1/key.1", 0.1, None),
            hit("fm1/knob.A:cw", 0.3, None),
            hit("fm1/knob.A:cw", 0.6, None),
            hit("fm1/key.2", 0.8, Some(Half::Top)),
        ];
        assert_eq!(moved_with(&hit("fm1/key.1", 0.2, None), &new), new[0]);
        // The title of a knob, and its side.
        assert_eq!(moved_with(&hit("fm1/knob.A:cw", 0.35, None), &new), new[1]);
        assert_eq!(moved_with(&hit("fm1/knob.A:cw", 0.55, None), &new), new[2]);
        // Stronger only over a dark knob.
        let at = |light, over_knob| {
            shade_of(
                &Hit {
                    light,
                    over_knob,
                    ..new[1].clone()
                },
                0.32,
            )
        };
        assert!(at(true, true) > 0.4);
        assert_eq!([at(true, false), at(false, true)], [0.32; 2]);
        // Gone: nothing is shaded, and it can still be let go of.
        for gone in [
            hit("fm1/key.3", 0.5, None),
            hit("fm1/key.2", 0.8, Some(Half::Bottom)),
        ] {
            let left = moved_with(&gone, &new);
            assert_eq!((&left.key, left.half), (&gone.key, gone.half));
            let mut px = [9u8; 10 * 10 * 4];
            shade_hit(&mut px, 10, 10, &left, 1.0);
            assert!(px.iter().all(|v| *v == 9));
        }
    }

    #[test]
    fn a_knob_waits_for_the_release_and_a_button_does_not() {
        let hit = |key: &str| Hit {
            key: key.into(),
            x: 0.0,
            y: 0.0,
            w: 0.1,
            h: 0.1,
            r: 0.0,
            half: None,
            light: false,
            over_knob: false,
        };
        assert!(hit("fm1/knob.SELECT:cw").turns_knob() && hit("fm1/knob.SELECT:ccw").turns_knob());
        assert!(!hit("fm1/btn.FX").turns_knob() && !hit("set:top").turns_knob());
        // A hand that shakes a little still clicks; twice as many dots make up a point at 200%.
        assert!(!moves_window(2.0, -2.0, KNOB_SLACK) && moves_window(-3.0, 3.0, KNOB_SLACK));
        assert!(!moves_window(5.0, 0.0, KNOB_SLACK * 2.0));
    }

    #[test]
    fn the_knob_goes_from_the_least_to_the_most() {
        let glide = |from, to| Glide { from, to };
        assert_eq!(opacity_after("fm1", 60, glide(63, 127)), OPACITY_MAX);
        assert_eq!(
            opacity_after("fm1", OPACITY_MAX, glide(127, 0)),
            OPACITY_MIN
        );
        // Bit by bit, each less than 1%, it gets as far as in one go.
        let slowly =
            |from: u8, now| (from..127).fold(now, |o, v| opacity_after("fm1", o, glide(v, v + 1)));
        assert_eq!(slowly(0, OPACITY_MIN), OPACITY_MAX);
        // Set to 30% in the menu with the knob far on the right: it goes on from there.
        let on = opacity_after("fm1", 30, glide(100, 101));
        assert!((30..=33).contains(&on), "{on}");
        assert_eq!(slowly(101, on), OPACITY_MAX);
        assert_eq!(
            [20, 24, 25, 47, 94, 95, 100].map(opacity_in_menu),
            [20, 20, 30, 50, 90, 100, 100]
        );
        let room = (1440.0, 875.0);
        assert_eq!(
            [0.0, 0.5, 1.0].map(|l| width_at(l, 0.65, 1.0, room)),
            [400.0, 800.0, 1200.0]
        );
        assert_eq!(width_at(1.0, 0.65, 2.0, (2880.0, 1750.0)), 2400.0);
        // No larger than the screen, also when that is low.
        assert_eq!(width_at(1.0, 0.65, 1.0, (1000.0, 875.0)), 1000.0);
        assert_eq!(width_at(1.0, 0.5, 1.0, (1440.0, 500.0)), 1000.0);
        assert_eq!(width_at(1.0, 0.65, 1.0, (300.0, 200.0)), 400.0);
    }

    #[test]
    fn a_sheet_grows_from_where_it_begins_unless_it_was_put_against_the_end() {
        let grown = |from, size, room| grown(from, size, room, AGAINST);
        let room = (0.0, 1000.0);
        assert_eq!(grown((20.0, 420.0), 600.0, room), 20.0);
        // Nearer to the end, but with room left there.
        assert_eq!(grown((400.0, 800.0), 500.0, room), 400.0);
        assert_eq!(grown((590.0, 990.0), 600.0, room), 390.0);
        assert_eq!(grown((600.0, 1000.0), 300.0, room), 700.0);
        // As wide as the room: from its beginning.
        assert_eq!(grown((0.0, 1000.0), 500.0, room), 0.0);
        // Pushed back into the room.
        assert_eq!(grown((250.0, 650.0), 900.0, room), 100.0);
        // Put a little outside: it stays there.
        assert_eq!(grown((-50.0, 350.0), 410.0, room), -50.0);
        assert_eq!(grown((650.0, 1050.0), 500.0, room), 550.0);
        // Another screen, on the left.
        assert_eq!(grown((-500.0, -10.0), 600.0, (-1000.0, 0.0)), -610.0);
    }

    #[test]
    fn a_sheet_is_back_in_its_place_at_the_size_it_had() {
        let sheets = Resizing::default();
        let room = ((0.0, 1000.0), (0.0, 800.0));
        let grow = |now: Sides, w: f64, h: f64| {
            let (x, y) = sheets.grow("fm1", now, (w, h), room, AGAINST);
            ((x, x + w), (y, y + h))
        };
        let put = ((500.0, 900.0), (300.0, 560.0));
        // Step by step, over the edges and back.
        let mut now = put;
        for w in [440.0, 500.0, 700.0, 900.0, 700.0, 500.0, 440.0] {
            now = grow(now, w, w * 0.65);
            assert!(now.0.1 <= 1000.0 && now.1.1 <= 800.0);
        }
        assert_eq!(grow(now, 400.0, 260.0), put);
        // Moved by hand meanwhile: that is its place from now on.
        grow(put, 900.0, 585.0);
        let moved = ((10.0, 910.0), (20.0, 605.0));
        assert_eq!(grow(moved, 400.0, 260.0), ((10.0, 410.0), (20.0, 280.0)));
    }

    #[test]
    fn each_device_has_the_width_limits_for_its_shape() {
        let height = |layout: &str| {
            let layout: serde_json::Value = serde_json::from_str(layout).unwrap();
            let body = layout["shapes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["style"] == "body")
                .unwrap();
            body["h"].as_f64().unwrap() / body["w"].as_f64().unwrap()
        };
        let fm1 = height(include_str!("../../src/layouts/fm1.json"));
        let smc = height(include_str!("../../src/layouts/smc-pad-pocket.json"));
        assert_eq!(width_limits(fm1), (400.0, 1200.0));
        assert_eq!(width_limits(smc), (200.0, 800.0));
    }

    #[test]
    fn opens_with_the_selected_sheet_then_follows_the_app_in_front() {
        let mut cfg = Config::default();
        let profile = |id: &str, keys: &[&str]| -> crate::config::Profile {
            let bindings: serde_json::Map<String, serde_json::Value> = keys
                .iter()
                .map(|k| ((*k).to_string(), serde_json::json!({ "label": "A" })))
                .collect();
            serde_json::from_value(
                serde_json::json!({ "id": id, "name": id, "app": id, "bindings": bindings }),
            )
            .unwrap()
        };
        cfg.profiles
            .push(profile("Paint", &["fm1/key.54", "smc-1/pad.1"]));
        cfg.profiles.push(profile("Photo", &["fm1/key.55"]));
        let open = |cfg: &Config, wanted, device: &str| {
            opening_profile(cfg, wanted, COMMON_PROFILE, &[device.to_string()])
        };

        // Turned on: the one open on the page, whatever is in front.
        assert_eq!(open(&cfg, Some("Photo"), "fm1"), "Photo");
        assert_eq!(open(&cfg, Some(COMMON_PROFILE), "fm1"), COMMON_PROFILE);
        assert_eq!(open(&cfg, Some("Photo"), "smc-1"), "Photo");
        // No valid selected profile: prefer the last or first assigned sheet.
        assert_eq!(open(&cfg, Some("gone"), "fm1"), "Paint");
        assert_eq!(open(&cfg, None, "fm1"), "Paint");
        assert_eq!(open(&Config::default(), None, "fm1"), COMMON_PROFILE);
        assert_eq!(
            opening_profile(&cfg, None, "Photo", &["fm1".into()]),
            "Photo"
        );
        // What is only in another preset is not on the sheet, unless that one is used.
        let mut second = Config::default();
        second
            .profiles
            .push(profile("Second", &["@top:smc-1/pad.1"]));
        let sets = second.profiles[1].action_sets.entry("smc-1".into());
        sets.or_default().on.insert(crate::config::Preset::Top);
        assert_eq!(open(&second, None, "smc-1"), COMMON_PROFILE);
        let sets = second.profiles[1].action_sets.get_mut("smc-1").unwrap();
        sets.off.insert(crate::config::Preset::Left);
        assert_eq!(open(&second, None, "smc-1"), "Second");
        assert_eq!(open(&second, None, "fm1"), COMMON_PROFILE);
        // An empty app profile stays empty even when common has assignments.
        let mut with_notes = cfg.clone();
        with_notes.profiles.push(profile("Notes", &[]));
        assert_eq!(open(&with_notes, Some("Notes"), "fm1"), "Notes");
        let common = profile(COMMON_PROFILE, &["fm1/key.56"]).bindings;
        with_notes
            .profiles
            .iter_mut()
            .find(|p| p.id == COMMON_PROFILE)
            .unwrap()
            .bindings = common;
        assert_eq!(open(&with_notes, Some("Notes"), "fm1"), "Notes");
        assert_eq!(front_profile(&with_notes, "Notes"), "Notes");

        // Switched to another app: its own one, or the common one even when it is empty.
        assert_eq!(front_profile(&cfg, "Photo"), "Photo");
        assert_eq!(front_profile(&cfg, "Finder"), COMMON_PROFILE);
    }

    #[test]
    fn a_profile_waits_for_the_pictures_of_every_sheet() {
        let key = |d: &str, p: &str| (d.to_string(), p.to_string());
        let mut images = std::collections::HashMap::from([
            (key("fm1", "common"), ()),
            (key("smc-1", "common"), ()),
            (key("fm1", "new"), ()),
        ]);
        let both = ["fm1".to_string(), "smc-1".to_string()];
        assert!(all_drawn(&images, &both, "common"));
        assert!(!all_drawn(&images, &both, "new"));
        assert!(all_drawn(&images, &both[..1], "new"));
        images.insert(key("smc-1", "new"), ());
        assert!(all_drawn(&images, &both, "new"));
        assert!(all_drawn(&images, &[], "gone"));
    }

    #[test]
    fn a_hit_covers_its_own_rectangle_only() {
        let hit: Hit =
            serde_json::from_str(r#"{"key":"fm1/a","x":0.2,"y":0.4,"w":0.1,"h":0.2,"r":0.01}"#)
                .unwrap();
        assert!(hit.contains(0.25, 0.5));
        assert!(!hit.contains(0.31, 0.5));
        assert!(!hit.contains(0.25, 0.39));
        // Saved before the buttons existed: off.
        assert!(
            !serde_json::from_str::<Settings>(r#"{"on":true}"#)
                .unwrap()
                .buttons
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept() {
        let dir = std::env::temp_dir().join(format!("patty-float-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("float.json");
        std::fs::write(&path, r#"{"on":tr"#).unwrap();
        let (settings, mut unread) = Settings::load(&path);
        assert!(settings == Settings::default() && unread);
        // Nobody has changed anything: it may be read the next time.
        assert!(path.exists());
        crate::memo::keep_unread(&path, &mut unread).unwrap();
        assert!(!unread && !path.exists());
        assert_eq!(
            std::fs::read(dir.join("float.json.broken-01.bak")).unwrap(),
            br#"{"on":tr"#
        );
        std::fs::write(&path, r#"{"on":true}"#).unwrap();
        let (settings, unread) = Settings::load(&path);
        assert!(settings.on && !unread);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_default_off_and_broken_values_are_fixed() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
        assert!(!s.on);
        let s: Settings =
            serde_json::from_str(r#"{"on":true,"opacity":3,"width":1,"device":"fm1"}"#).unwrap();
        let s = s.sanitized();
        assert!(s.on);
        assert_eq!(s.opacity, OPACITY_MIN);
        assert_eq!(s.devices, ["fm1"]);
        let s: Settings =
            serde_json::from_str(r#"{"places":{"fm1":{"x":1,"top":2,"width":1}}}"#).unwrap();
        assert_eq!(s.sanitized().places["fm1"].width, WIDTH_MIN);
    }

    #[test]
    fn each_device_has_its_own_opacity_once_it_is_changed() {
        // From before: one for all.
        let s: Settings = serde_json::from_str(r#"{"opacity":60}"#).unwrap();
        let mut s = s.sanitized();
        assert_eq!((s.opacity_of("own"), s.opacity_of("smc-1")), (60, 60));
        assert!(s.turn_opacity(&["own".into()], Glide { from: 0, to: 127 }));
        assert_eq!(
            (s.opacity_of("own"), s.opacity_of("smc-1")),
            (OPACITY_MAX, 60)
        );
        // Nothing more to turn, or none to turn it for.
        assert!(!s.turn_opacity(&["own".into()], Glide { from: 100, to: 127 }));
        assert!(!s.turn_opacity(&[], Glide { from: 127, to: 0 }));
        s.set_opacity("smc-1", 30);
        // An older version still finds the one for all.
        let saved = serde_json::to_value(&s).unwrap();
        assert_eq!(saved["opacity"], 60);
        assert_eq!(serde_json::from_value::<Settings>(saved).unwrap(), s);
        let s: Settings = serde_json::from_str(r#"{"opacities":{"fm1":3}}"#).unwrap();
        assert_eq!(s.sanitized().opacity_of("fm1"), OPACITY_MIN);
    }

    fn two_devices() -> Vec<Device> {
        ["fm1", "smc-1"]
            .map(|id| Device {
                id: id.into(),
                name: id.into(),
            })
            .to_vec()
    }

    #[test]
    fn the_place_of_the_single_window_goes_to_the_device_that_was_in_it() {
        let known = two_devices();
        let old = |device: &str| {
            let raw = format!(r#"{{"on":true,"device":{device},"x":10,"top":20,"width":700}}"#);
            let mut s = serde_json::from_str::<Settings>(&raw).unwrap().sanitized();
            s.adopt_old_place(&known);
            s
        };
        let place = Place {
            x: 10.0,
            top: 20.0,
            width: 700.0,
        };
        for (device, id) in [("null", "fm1"), ("\"smc-1\"", "smc-1")] {
            let s = old(device);
            assert_eq!(s.shown(&known), [id]);
            assert_eq!(s.places.len(), 1);
            assert_eq!(s.places[id], place);
            // Written in the new form, and read back as it was.
            let raw = serde_json::to_string(&s).unwrap();
            let mut again = serde_json::from_str::<Settings>(&raw).unwrap().sanitized();
            again.adopt_old_place(&known);
            assert_eq!(again, s);
        }
    }

    #[test]
    fn each_device_is_shown_or_hidden_by_itself() {
        let known = two_devices();
        let mut s = Settings {
            on: true,
            ..Settings::default()
        };
        assert_eq!(s.shown(&known), ["fm1"]);
        s.toggle_device("smc-1", &known);
        assert_eq!(s.shown(&known), ["fm1", "smc-1"]);
        s.toggle_device("fm1", &known);
        assert_eq!(s.shown(&known), ["smc-1"]);
        // The last one: off, and the same one next time.
        s.toggle_device("smc-1", &known);
        assert!(!s.on);
        assert_eq!(s.shown(&known), ["smc-1"]);
        // It was removed from the list of devices.
        assert_eq!(s.shown(&known[..1]), ["fm1"]);
        assert!(s.shown(&[]).is_empty());
    }

    #[test]
    fn the_switch_of_a_device_leaves_the_others_alone() {
        let known = two_devices();
        let mut s = Settings {
            devices: vec!["fm1".into(), "smc-1".into()],
            ..Settings::default()
        };
        s.set_device("smc-1", false, &known);
        assert!(!s.on);
        // All of it was hidden: only the one that was switched on comes up.
        s.set_device("smc-1", true, &known);
        assert!(s.on);
        assert_eq!(s.shown(&known), ["smc-1"]);
        s.set_device("smc-1", true, &known);
        assert_eq!(s.shown(&known), ["smc-1"]);
        s.set_device("fm1", true, &known);
        assert_eq!(s.shown(&known), ["fm1", "smc-1"]);
        s.set_device("smc-1", false, &known);
        assert_eq!(s.shown(&known), ["fm1"]);
        // Just added, and not in the list yet.
        s.set_device("smc-2", true, &known);
        assert_eq!(s.devices, ["fm1", "smc-2"]);
        s.set_device("smc-2", false, &known);
        s.set_device("fm1", false, &known);
        assert!(!s.on);
    }

    #[test]
    fn a_window_keeps_clear_of_one_whose_picture_comes_later() {
        let place = Place {
            x: 300.0,
            top: 900.0,
            width: 740.0,
        };
        let s = Settings {
            places: BTreeMap::from([("fm1".to_string(), place)]),
            ..Settings::default()
        };
        let both = ["fm1".to_string(), "smc-1".to_string()];
        assert_eq!(s.place_of_another("smc-1", &both), Some(place));
        assert_eq!(s.place_of_another("fm1", &both), None);
        // Hidden: nothing to keep clear of.
        assert_eq!(s.place_of_another("smc-1", &both[1..]), None);
    }

    #[test]
    fn the_second_window_opens_next_to_the_first() {
        assert_eq!(beside((40.0, 560.0), 520.0, (0.0, 1440.0)), Some(576.0));
        assert_eq!(beside((900.0, 1420.0), 520.0, (0.0, 1440.0)), Some(364.0));
        assert_eq!(beside((300.0, 1100.0), 520.0, (0.0, 1440.0)), None);
        let work = WinRect {
            left: 0,
            top: 0,
            right: 1440,
            bottom: 860,
        };
        let first = WinRect {
            left: 40,
            top: 500,
            right: 560,
            bottom: 820,
        };
        assert_eq!(place_beside(first, 520, 500, &[work]), Some((576.0, 360.0)));
        assert_eq!(place_beside(first, 520, 500, &[]), None);
    }

    #[test]
    fn settings_from_before_the_front_switch_stay_in_front() {
        let s: Settings =
            serde_json::from_str(r#"{"on":true,"locked":true,"buttons":true}"#).unwrap();
        assert!(s.on && s.front && s.buttons);
    }

    #[test]
    fn windows_pen_and_mouse_drag_end_rules() {
        assert!(!is_pen_or_touch_extra_info(0));
        assert!(is_pen_or_touch_extra_info(0xFF51_5700));
        assert!(is_pen_or_touch_extra_info(0xFF51_5780)); // touch flag bit 7
        assert!(!is_pen_or_touch_extra_info(0xFF51_5600));

        // Regular mouse: ends immediately when released even before the first timer tick.
        assert!(!should_end_drag_on_timer(true, false, true));
        assert!(should_end_drag_on_timer(true, false, false));
        assert!(should_end_drag_on_timer(true, true, false));

        // Pen/touch: keeps dragging when GetAsyncKeyState never reports pressed,
        // but still ends on release if the driver does update GetAsyncKeyState.
        assert!(!should_end_drag_on_timer(false, false, false));
        assert!(!should_end_drag_on_timer(false, false, true));
        assert!(should_end_drag_on_timer(false, true, false));
    }

    #[test]
    fn windows_monitor_overlap_and_fallback_placement() {
        let primary = WinRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let secondary = WinRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        let works = [primary, secondary];

        assert!(overlaps_work_area(
            primary,
            WinRect {
                left: 100,
                top: 100,
                right: 600,
                bottom: 400,
            }
        ));
        assert!(!overlaps_work_area(
            primary,
            WinRect {
                left: -470,
                top: 100,
                right: 30,
                bottom: 400,
            }
        ));

        // Saved position on secondary monitor is preserved.
        assert_eq!(
            place_window(Some(2100.0), Some(120.0), 500, 300, &works, primary),
            (2100, 120)
        );
        // Saved position off-screen falls back to bottom-left of primary.
        assert_eq!(
            place_window(Some(5000.0), Some(120.0), 500, 300, &works, primary),
            (40, 1040 - 300 - 40)
        );
        // Missing position also uses bottom-left of primary.
        assert_eq!(
            place_window(None, None, 500, 300, &works, primary),
            (40, 1040 - 300 - 40)
        );
    }

    #[test]
    fn only_the_half_that_reacts_is_shaded() {
        let mut hit = Hit {
            key: "k".into(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 0.5,
            r: 0.25,
            half: Some(Half::Top),
            light: false,
            over_knob: false,
        };
        let shaded = |hit: &Hit| {
            let mut px = [100, 100, 100, 255].repeat(20 * 20);
            shade_hit(&mut px, 20, 20, hit, 0.5);
            move |x: usize, y: usize| px[(y * 20 + x) * 4]
        };
        let top = shaded(&hit);
        assert_eq!((top(10, 2), top(10, 9), top(10, 10)), (50, 50, 100));
        // Round outside, square where the halves meet.
        assert_eq!((top(0, 0), top(0, 9)), (100, 50));
        hit.y = 0.5;
        hit.half = Some(Half::Bottom);
        hit.light = true;
        let bottom = shaded(&hit);
        assert_eq!(
            (bottom(10, 9), bottom(10, 10), bottom(0, 10)),
            (100, 178, 178)
        );
        assert_eq!(bottom(0, 19), 100);
        // Pictures from before the halves have neither.
        let old: Hit =
            serde_json::from_str(r#"{"key":"k","x":0,"y":0,"w":1,"h":1,"r":0}"#).unwrap();
        assert_eq!((old.half, old.light, old.is_long()), (None, false, false));
    }

    #[test]
    fn the_screen_fills_its_place_and_nothing_else() {
        let mut px = [7u8; 10 * 10 * 4];
        let at = Area {
            x: 0.2,
            y: 0.3,
            w: 0.4,
            h: 0.4,
        };
        let red = image::RgbaImage::from_pixel(240, 240, image::Rgba([255, 0, 0, 255]));
        put_screen(&mut px, 10, 10, at, &red);
        for (i, p) in px.chunks(4).enumerate() {
            let (x, y) = (i % 10, i / 10);
            let inside = (2..6).contains(&x) && (3..7).contains(&y);
            assert_eq!(p, if inside { [0, 0, 255, 255] } else { [7; 4] }, "{x} {y}");
        }
        // Past the edge of the picture there is nothing to draw on.
        put_screen(&mut px, 10, 10, Area { x: 0.9, ..at }, &red);
        put_screen(&mut px, 10, 10, Area { y: 1.5, ..at }, &red);
    }

    #[test]
    fn a_picture_is_scaled_again_only_for_another_size_or_picture() {
        let picture = |v: u8| Arc::new(image::RgbaImage::from_pixel(8, 4, image::Rgba([v; 4])));
        let (first, second) = (picture(255), picture(0));
        let mut scaled = Scaled::default();
        let at = scaled.get(&first, None, 4, 2).as_ptr();
        assert_eq!(scaled.get(&first, None, 4, 2), [255; 4 * 2 * 4]);
        assert_eq!(scaled.get(&first, None, 4, 2).as_ptr(), at);
        assert_eq!(scaled.get(&first, None, 2, 1).len(), 2 * 4);
        assert_eq!(scaled.get(&first, None, 8, 4).len(), 8 * 4 * 4);
        assert_eq!(scaled.get(&second, None, 8, 4), [0; 8 * 4 * 4]);
    }

    #[test]
    fn the_screen_is_kept_with_the_picture_until_either_changes() {
        let picture = |v: u8| Arc::new(image::RgbaImage::from_pixel(8, 4, image::Rgba([v; 4])));
        let screen = |x: f64, color| {
            let at = Area {
                x,
                y: 0.0,
                w: 0.5,
                h: 1.0,
            };
            (at, Arc::new(Canvas::of_one_color(color)))
        };
        let (first, second) = (picture(255), picture(0));
        let (red, blue) = (screen(0.0, [255, 0, 0]), screen(0.0, [0, 0, 255]));
        let (r, b) = ([0, 0, 255, 255], [255, 0, 0, 255]);
        let mut scaled = Scaled::default();
        // The left and the right pixel of a row.
        let mut seen = |picture, screen, w: u32| {
            let px = scaled.get(picture, screen, w, w / 2).as_chunks::<4>().0;
            assert_eq!(px.len() as u32, w * w / 2);
            (px[0], px[w as usize - 1])
        };
        assert_eq!(seen(&first, None, 4), ([255; 4], [255; 4]));
        assert_eq!(seen(&first, Some(&red), 4), (r, [255; 4]));
        assert_eq!(seen(&first, Some(&red), 4), (r, [255; 4]));
        // Another song or minute.
        assert_eq!(seen(&first, Some(&blue), 4), (b, [255; 4]));
        assert_eq!(seen(&first, Some(&blue), 8), (b, [255; 4]));
        assert_eq!(seen(&second, Some(&blue), 8), (b, [0; 4]));
        // Elsewhere, and turned off: nothing of the last one is left.
        let elsewhere = (screen(0.5, [0; 3]).0, red.1.clone());
        assert_eq!(seen(&second, Some(&elsewhere), 8), ([0; 4], r));
        assert_eq!(seen(&second, None, 8), ([0; 4], [0; 4]));
        assert_eq!(seen(&second, Some(&red), 8), (r, [0; 4]));
    }

    #[test]
    fn a_kept_screen_is_not_scaled_again() {
        let picture = Arc::new(image::RgbaImage::from_pixel(8, 4, image::Rgba([255; 4])));
        let at = Area {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        };
        let screen = (at, Arc::new(Canvas::of_one_color([255, 0, 0])));
        let mut scaled = Scaled::default();
        scaled.get(&picture, Some(&screen), 8, 4);
        // A mark that drawing anything again would wipe out.
        scaled.bgra[0] = 9;
        assert_eq!(scaled.get(&picture, Some(&screen), 8, 4)[0], 9);
        let same_look = (at, Arc::new(Canvas::of_one_color([255, 0, 0])));
        assert_eq!(scaled.get(&picture, Some(&same_look), 8, 4)[0], 0);
    }

    #[test]
    fn windows_premultiplied_bgra_and_grip_and_menu_commands() {
        // Straight RGBA: (255, 128, 0, 128) -> premultiplied BGRA: (0, 64, 128, 128).
        let bgra = rgba_to_premultiplied_bgra(&[255, 128, 0, 128]);
        assert_eq!(bgra, vec![0, 64, 128, 128]);

        // Hover grip paints into the bottom-right corner on a transparent canvas.
        let canvas = vec![0u8; 32 * 32 * 4];
        let mut with_grip = rgba_to_premultiplied_bgra(&canvas);
        draw_grip(&mut with_grip, 32, 32, 1.0, 80);
        let painted_pixels = with_grip
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert!(painted_pixels > 10);

        assert_eq!(opacity_to_alpha(100), 255);
        assert_eq!(opacity_to_alpha(20), 51);
        assert_eq!(
            decode_menu_cmd(CMD_DEVICE_BASE + 1, 2),
            Some(MenuAction::Device(1))
        );
        assert_eq!(decode_menu_cmd(CMD_DEVICE_BASE + 2, 2), None);
        assert_eq!(
            decode_menu_cmd(CMD_OPACITY_BASE + 80, 2),
            Some(MenuAction::Opacity(80))
        );
        assert_eq!(
            decode_menu_cmd(CMD_BUTTONS, 2),
            Some(MenuAction::ToggleButtons)
        );
        assert_eq!(
            decode_menu_cmd(CMD_SCREEN, 2),
            Some(MenuAction::ToggleScreen)
        );
        assert_eq!(decode_menu_cmd(CMD_FRONT, 2), Some(MenuAction::ToggleFront));
        assert_eq!(decode_menu_cmd(CMD_HIDE, 2), Some(MenuAction::Hide));
        assert_eq!(decode_menu_cmd(0, 2), None);

        // Taskbar / tray shell focus is always ignored.
        assert!(should_ignore_foreground_switch(
            true,
            Some(100),
            200,
            "Shell_TrayWnd"
        ));
        assert!(should_ignore_foreground_switch(
            false,
            None,
            200,
            "NotifyIconOverflowWindow"
        ));
        // Returning focus to the same window that was in front on open keeps `opening`.
        assert!(should_ignore_foreground_switch(
            true,
            Some(100),
            100,
            "CLIPStudioPaint"
        ));
        // Switching to a different external app leaves `opening`.
        assert!(!should_ignore_foreground_switch(
            true,
            Some(100),
            300,
            "Notepad"
        ));
        // Once `opening` is false, even the original window triggers normal foreground tracking.
        assert!(!should_ignore_foreground_switch(
            false,
            Some(100),
            100,
            "CLIPStudioPaint"
        ));
    }

    #[test]
    fn corner_size_and_grip_inset_across_widths_and_scales() {
        let approx = |a: f64, b: f64| (a - b).abs() < 1e-9;

        // Scale 1.0: widths 400, 520, 800, 1200
        for (w, win_corner, mac_corner, inset) in [
            (400.0, 24.0, 28.0, 0.0),
            (520.0, 24.0, 28.0, 0.0),
            (800.0, 32.0, 32.0, 800.0 * 0.0186 - 11.94),
            (1200.0, 48.0, 48.0, 1200.0 * 0.0186 - 11.94),
        ] {
            assert!(
                approx(corner_size(w, CORNER_WIN, 1.0), win_corner),
                "win corner at w={w}"
            );
            assert!(
                approx(corner_size(w, CORNER_MAC, 1.0), mac_corner),
                "mac corner at w={w}"
            );
            assert!(approx(grip_inset(w, 1.0), inset), "inset at w={w}");
        }

        // Scale 1.5: widths 400, 520, 800, 1200
        for (w, win_corner, mac_corner, inset) in [
            (400.0, 36.0, 42.0, 0.0),
            (520.0, 36.0, 42.0, 0.0),
            (800.0, 36.0, 42.0, 0.0),
            (1200.0, 48.0, 48.0, 1200.0 * 0.0186 - 11.94 * 1.5),
        ] {
            assert!(
                approx(corner_size(w, CORNER_WIN, 1.5), win_corner),
                "win corner at w={w}, s=1.5"
            );
            assert!(
                approx(corner_size(w, CORNER_MAC, 1.5), mac_corner),
                "mac corner at w={w}, s=1.5"
            );
            assert!(approx(grip_inset(w, 1.5), inset), "inset at w={w}, s=1.5");
        }
    }

    #[test]
    fn grip_lines_stay_outside_rounded_body_at_large_widths() {
        for width in [800u32, 1200u32] {
            let w_f = f64::from(width);
            let height = (w_f * 618.0 / 973.0).round() as u32;
            let h_f = f64::from(height);
            let pad = w_f * 2.0 / 973.0;
            let radius = w_f * 55.0 / 973.0;
            let cx = w_f - pad - radius;
            let cy = h_f - pad - radius;

            let mut bgra = vec![0u8; (width * height * 4) as usize];
            let opacity = 80;
            let hit_alpha = min_hit_alpha(opacity);
            draw_grip(&mut bgra, width, height, 1.0, opacity);

            let mut line_pixels = 0usize;
            for y in 0..height {
                for x in 0..width {
                    let idx = ((y * width + x) * 4) as usize;
                    // Line pixels have non-zero gray color (or alpha above the hit-fill alpha).
                    if bgra[idx + 3] > hit_alpha || bgra[idx] > 0 {
                        line_pixels += 1;
                        let px = f64::from(x) + 0.5;
                        let py = f64::from(y) + 0.5;
                        let inside_rounded_corner =
                            px >= cx && py >= cy && (px - cx).hypot(py - cy) < radius;
                        let inside_straight_body =
                            px < w_f - pad && py < h_f - pad && (px < cx || py < cy);
                        assert!(
                            !inside_rounded_corner && !inside_straight_body,
                            "grip pixel ({px}, {py}) entered body at width={width}"
                        );
                    }
                }
            }
            assert!(line_pixels > 0, "expected grip lines at width={width}");
        }
    }

    #[test]
    fn grip_hit_fill_respects_opacity_and_existing_body_pixels() {
        // Minimum hit alpha stays non-zero after multiplying by SourceConstantAlpha at every opacity.
        assert_eq!(min_hit_alpha(OPACITY_MIN), 5);
        for opacity in OPACITY_MIN..=OPACITY_MAX {
            let hit = u16::from(min_hit_alpha(opacity));
            let sca = u16::from(opacity_to_alpha(opacity));
            assert!(
                (hit * sca) / 255 >= 1,
                "effective alpha dropped to 0 at opacity={opacity}"
            );
            assert!(
                ((hit - 1) * sca) / 255 == 0,
                "hit alpha {hit} is larger than minimal at opacity={opacity}"
            );
        }

        // Paint a body pixel inside the hit-fill band (away from the 3 grip lines) and verify it is
        // untouched while transparent pixels in the band get `min_hit_alpha(20) == 5` and pixels
        // outside the band (closer than `inset` to the bottom-right edge) remain 0.
        let (w, h) = (800u32, 508u32);
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let body_pixel = [10u8, 20, 30, 255];
        // At w=800, s=1: corner=32, inset=2.94; pixel (w - 28, h - 28) is inside [inset, corner]
        // and inside the body, well past the outermost grip line.
        let bx = w - 28;
        let by = h - 28;
        let b_idx = ((by * w + bx) * 4) as usize;
        bgra[b_idx..b_idx + 4].copy_from_slice(&body_pixel);

        draw_grip(&mut bgra, w, h, 1.0, OPACITY_MIN);

        assert_eq!(
            &bgra[b_idx..b_idx + 4],
            &body_pixel,
            "existing body pixel must not be modified"
        );

        // Transparent pixel inside the hit band (between the grip lines and the body):
        // from_right = 10.5, from_bottom = 25.5 -> in [2.94, 32.0] and away from the 3 lines.
        let gx = w - 11;
        let gy = h - 26;
        let g_idx = ((gy * w + gx) * 4) as usize;
        assert_eq!(bgra[g_idx..g_idx + 3], [0, 0, 0]);
        assert_eq!(bgra[g_idx + 3], 5);

        // Transparent pixel closer than `inset` (2.94) to the bottom-right edge stays alpha 0.
        let ox = w - 1;
        let oy = h - 1;
        let o_idx = ((oy * w + ox) * 4) as usize;
        assert_eq!(bgra[o_idx + 3], 0);
    }
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn only_pictures_of_the_preset_in_use_are_left() {
        use crate::config::Preset;
        let fm1 = serde_json::json!({"id": "fm1", "layout": "fm1", "name": ""});
        let mut config = Config {
            devices: vec![serde_json::from_value(fm1).unwrap()],
            ..Config::default()
        };
        let id = config.profiles[0].id.clone();
        // Made in 1.2.0: the first one is on the left, and Top besides it.
        config.profiles[0].action_sets.insert(
            "fm1".into(),
            serde_json::from_value(serde_json::json!({"on": ["top"], "home": "left"})).unwrap(),
        );
        assert_eq!(config.profiles[0].preset("fm1"), Some(Preset::Top));
        let image = |drawn_as: Option<&str>, png: u8| crate::float_cache::Image {
            generation: 1,
            png: vec![png],
            hits: vec![],
            screen: None,
            drawn_as: drawn_as.map(str::to_string),
        };
        let key = |name: &str| ("fm1".to_string(), name.to_string());
        let left = |images: &std::collections::HashMap<_, crate::float_cache::Image>| {
            images.get(&key(&id)).map(|i| i.png[0])
        };
        let top = format!("@top:{id}");
        let mut images = [
            (key(&id), image(Some("fm1"), 1)),
            (key(&top), image(Some("@top:fm1"), 2)),
        ]
        .into();
        keep_sets_in_use(&config, &mut images);
        assert_eq!(left(&images), Some(2));
        // Once more changes nothing, and without the right one there is none.
        keep_sets_in_use(&config, &mut images);
        assert_eq!(left(&images), Some(2));
        let mut images = [(key(&id), image(Some("fm1"), 1))].into();
        keep_sets_in_use(&config, &mut images);
        assert_eq!(left(&images), None);
        // The right one is found also when there is none under the name of the profile.
        let mut last = image(Some("@top:fm1"), 2);
        last.generation = 7;
        let mut images = [(key(&top), last)].into();
        keep_sets_in_use(&config, &mut images);
        assert_eq!(left(&images), Some(2));
        images.remove(&key(&top));
        assert_eq!(last_generation(&images), 7, "not how many there are");
        // Before there were any.
        let mut images = [(key(&id), image(None, 3))].into();
        keep_sets_in_use(&config, &mut images);
        assert_eq!(left(&images), Some(3));
    }

    #[test]
    fn the_preset_marks_of_an_earlier_version_are_taken_out_of_its_picture() {
        let hit = |key: &str, x: f64| Hit {
            key: key.into(),
            x,
            y: 0.1,
            w: 0.1,
            h: 0.5,
            r: 0.0,
            half: None,
            light: false,
            over_knob: false,
        };
        let (body, ink) = (image::Rgba([9, 8, 7, 255]), image::Rgba([200, 0, 0, 255]));
        let mut drawn = image::RgbaImage::from_pixel(40, 20, body);
        for x in 12..20 {
            for y in 4..8 {
                drawn.put_pixel(x, y, ink);
            }
        }
        // A button, further down.
        drawn.put_pixel(14, 15, ink);
        let mut png = Vec::new();
        (drawn.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)).unwrap();
        let picture = |hits: Vec<Hit>| crate::float_cache::Image {
            generation: 1,
            png: png.clone(),
            hits,
            screen: None,
            drawn_as: None,
        };
        let key = |profile: &str| ("fm1".to_string(), profile.to_string());
        let button = hit("fm1/btn.FX", 0.3);
        let mut images = std::collections::HashMap::from([
            (
                key("marked"),
                picture(vec![
                    button.clone(),
                    hit("smc-1/set:left", 0.3),
                    hit("smc-1/set:top", 0.4),
                ]),
            ),
            (key("plain"), picture(vec![button.clone()])),
        ]);
        assert_eq!(erase_preset_marks(&mut images), [key("marked")]);
        assert_eq!(images[&key("marked")].hits, [button]);
        assert_eq!(images[&key("plain")].png, png);
        let mut wanted = image::RgbaImage::from_pixel(40, 20, body);
        wanted.put_pixel(14, 15, ink);
        let left = image::load_from_memory(&images[&key("marked")].png).unwrap();
        assert_eq!(left.into_rgba8(), wanted);
        assert!(erase_preset_marks(&mut images).is_empty(), "only once");
    }

    #[test]
    fn a_picture_of_an_earlier_version_gets_the_place_of_the_screen() {
        let device = |id: &str, layout: &str| {
            serde_json::from_value::<crate::config::Instance>(
                serde_json::json!({"id": id, "layout": layout, "name": ""}),
            )
            .unwrap()
        };
        let devices = [device("a", "fm1"), device("b", "smc-pad-pocket")];
        let new = Area {
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.5,
        };
        let old = r#"{"hits":[]}"#;
        let mut images = std::collections::HashMap::new();
        for (id, profile, screen) in [
            ("a", "old", None),
            ("a", "new", Some(new)),
            ("b", "old", None),
        ] {
            let mut image: crate::float_cache::Image = serde_json::from_str(old).unwrap();
            image.screen = screen;
            images.insert((id.to_string(), profile.to_string()), image);
        }
        place_old_screens(&devices, &mut images);
        let screen = |id: &str, profile: &str| images[&(id.into(), profile.into())].screen;
        assert_eq!(screen("a", "old"), Some(OLD_FM1_SCREEN));
        assert_eq!(screen("a", "new"), Some(new));
        assert_eq!(screen("b", "old"), None);
    }

    #[test]
    fn the_screen_is_not_shown_until_it_is_asked_for() {
        let s: Settings = serde_json::from_str(r#"{"on":true,"buttons":true}"#).unwrap();
        assert!(!s.screen);
        let s: Settings = serde_json::from_str(r#"{"on":true,"screen":true}"#).unwrap();
        assert!(s.screen);
    }
}
