//! Floating picture of a device with its assignments, kept above every app (macOS & Windows).
//!
//! The page renders one PNG per device and profile and hands them over; this side only swaps the
//! picture when another app comes to the front. While it is off there is no window and no observer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::path::PathBuf;
use std::sync::Arc;

use crate::config::{
    ActionSets, COMMON_PROFILE, Config, Preset, device_of, has_knob, picked_set, sheet_name,
    split_preset,
};
use crate::runtime::Shared;

/// Held from a change of the settings until it is in float.json, so the file gets the latest one.
/// Whether the file still holds what could not be read.
#[cfg(any(target_os = "macos", target_os = "windows"))]
static SAVING: std::sync::Mutex<bool> = std::sync::Mutex::new(false);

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
    /// Clicking a control in the picture runs it (macOS only so far).
    pub buttons: bool,
    /// Percent.
    pub opacity: u8,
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
            opacity: 80,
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
}

/// What the picture in a window is: the name of its sheet, and `Image::drawn_as`.
#[cfg(any(target_os = "macos", target_os = "windows"))]
type Drawn = (String, Option<String>);

/// The body of the device in the picture, in the same fractions, and the colour (0xRRGGBB) of the
/// line around it while the buttons can be pressed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub struct Edge {
    pub color: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub r: f64,
}

/// The side each device is on, as in `Runtime::side_of`, and what is used there.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
struct Sides {
    knob: Option<Preset>,
    picked: BTreeMap<String, BTreeMap<String, Preset>>,
    /// By profile, and by device.
    sets: BTreeMap<String, BTreeMap<String, ActionSets>>,
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
/// Held while the sides are read and handed on.
#[cfg(any(target_os = "macos", target_os = "windows"))]
static SIDE_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Sides {
    fn now(shared: &Shared) -> Self {
        let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
        Sides {
            knob: rt.side(),
            picked: rt.config.sets_in_use.clone(),
            sets: (rt.config.profiles.iter())
                .filter(|p| !p.action_sets.is_empty())
                .map(|p| (p.id.clone(), p.action_sets.clone()))
                .collect(),
        }
    }

    /// The sheets to look for, the best first. Where the knob is on a side without a preset, that is
    /// the one with the knob there: `floatSheets` in float.js.
    fn sheets(&self, profile: &str, device: &str) -> [String; 3] {
        let side = self.knob.filter(|side| {
            let sets = self.sets.get(profile).and_then(|d| d.get(device));
            has_knob(device) && sets.is_some_and(|s| !s.is_on(device, *side))
        });
        let used = self.of(profile, device);
        [side.or(used), used, None].map(|preset| sheet_name(profile, preset))
    }

    /// The preset in use; `None` is the first one.
    fn of(&self, profile: &str, device: &str) -> Option<Preset> {
        let side = if has_knob(device) {
            self.knob
        } else {
            (self.picked.get(profile)).and_then(|devices| devices.get(device).copied())
        };
        self.sets.get(profile)?.get(device)?.in_use(device, side)
    }
}

impl Hit {
    /// It picks a preset, and is there whether or not the picture is used as buttons.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    fn picks_set(&self) -> bool {
        picked_set(&self.key).is_some()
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
                let owner = device_of(split_preset(key).0);
                !b.is_empty() && devices.iter().any(|d| d == owner)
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
    devices, has_picture, init, raise_with_main, set_device, set_devices, set_image, side_changed,
    view,
};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::{
    devices, has_picture, init, raise_with_main, set_device, set_devices, set_image, side_changed,
    view,
};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod stub {
    use super::*;

    const UNSUPPORTED: &str = "チートシートの表示は、今のところMacだけで使えます";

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
    pub fn set_on(_on: bool, _profile: Option<String>) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn set_device(_id: &str, _on: bool, _profile: Option<String>) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn side_changed() {}
    pub fn raise_with_main(_main: tauri::Window) {}
    pub fn set_devices(_devices: Vec<Device>, _profiles: Vec<String>) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn set_image(
        _device: String,
        _profile: String,
        _png: Vec<u8>,
        _hits: Vec<Hit>,
        _edge: Option<Edge>,
        _drawn_as: Option<String>,
    ) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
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
    use std::sync::{Mutex, MutexGuard, OnceLock, Weak};
    use std::time::Duration;

    use objc2::rc::Retained;
    use objc2::{
        AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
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

    struct Inner {
        settings: Settings,
        devices: Vec<Device>,
        images: HashMap<(String, String), Image>,
        generation: u64,
        profile: String,
        /// Where the MASTER knob of the FM-1 is (A-07), and what is picked on the other devices.
        sides: super::Sides,
        /// Just turned on, and no other app has come to the front since.
        opening: bool,
        /// The profile open on the page when it was turned on there.
        wanted: Option<String>,
    }

    impl Inner {
        /// The picture of this device: that of the preset in use, where the profile has it.
        fn picture(&self, device: &str) -> (String, String) {
            (self.sides.sheets(&self.profile, device).into_iter())
                .map(|sheet| (device.to_string(), sheet))
                .find(|key| self.images.contains_key(key))
                .unwrap_or_else(|| (device.to_string(), self.profile.clone()))
        }

        fn shown_devices(&self) -> Vec<String> {
            self.settings.shown(&self.devices)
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
            .ok_or_else(|| "チートシートの準備ができていません".into())
    }

    fn lock(c: &Ctx) -> MutexGuard<'_, Inner> {
        c.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn init(app: &AppHandle, shared: &Arc<Shared>, dir: &std::path::Path) {
        let path = dir.join("float.json");
        let (mut devices, images) = float_cache::load(&dir.join("float-cache"));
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
                generation: images.len() as u64,
                images,
                profile: COMMON_PROFILE.into(),
                sides: super::Sides::now(shared),
                opening: false,
                wanted: None,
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
            let raw = serde_json::to_vec_pretty(&next);
            (next, raw)
        };
        let saved = raw.map_err(|e| e.to_string()).and_then(|raw| {
            crate::memo::keep_unread(&c.path, &mut unread)?;
            crate::write_atomic(&c.path, &raw)
        });
        if let Err(e) = saved {
            eprintln!("Patty: could not save float.json: {e}");
        }
        Some(next)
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
        edge: Option<Edge>,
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
                edge,
                drawn_as,
            };
            float_cache::save(&c.path.with_file_name("float-cache"), &key, &image);
            inner.images.insert(key, image);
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

    /// The MASTER knob is on another side, or another preset was picked: its picture.
    pub fn side_changed() {
        let Some(c) = CTX.get() else { return };
        // The knob is heard on the thread of the keys, which must not wait while pictures are saved.
        spawn("patty-float-side", move || {
            // One after the other, so that the last one stays.
            let _turn = super::SIDE_TURN.lock().unwrap_or_else(|p| p.into_inner());
            let Some(shared) = c.shared.upgrade() else {
                return;
            };
            let sides = super::Sides::now(&shared);
            lock(c).sides = sides;
            refresh(c);
        });
    }

    /// Finds the profile of the app in front the same way a pressed control does, off the main thread.
    /// Patty itself coming to the front changes nothing.
    fn follow_front_app(delay: Duration) {
        let Some(c) = CTX.get() else { return };
        if !lock(c).settings.on {
            return;
        }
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
                inner.opening = false;
                inner.profile = profile;
            }
            refresh(c);
        });
    }

    fn patty_is_in_front() -> bool {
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

    fn refresh(c: &'static Ctx) {
        if let Err(e) = c.app.run_on_main_thread(move || refresh_on_main(c)) {
            eprintln!("Patty: could not update the floating picture: {e}");
        }
    }

    fn refresh_on_main(c: &'static Ctx) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        /// The picture, its controls, the lit edge and what it is.
        type Drawing = (Vec<u8>, Vec<Hit>, Option<Edge>, Drawn);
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
                            img.edge.clone(),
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
                if let Some((png, hits, edge, drawn)) = sheet.new {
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
                    ui.grip.ivars().edge.replace(edge);
                    ui.grip.ivars().drawn.replace(drawn);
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
        ui.panel.setAlphaValue(f64::from(settings.opacity) / 100.0);
        if ui.grip.ivars().buttons.replace(settings.buttons) != settings.buttons {
            if !settings.buttons {
                ui.grip.release();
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
        panel.setTitle(&NSString::from_str("Pattyチートシート"));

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
        edge: RefCell<Option<Edge>>,
        device: RefCell<String>,
        /// The one the picture was made for, so what runs is what is written on it.
        drawn: RefCell<Drawn>,
        /// The control drawn as pressed; a moment longer than it is held, or a click would not show.
        pressed: RefCell<Option<Hit>>,
        held: Cell<bool>,
        moving: Cell<bool>,
    }

    /// The picture and key of a press; no picture for a release.
    type PressJob = (Option<Drawn>, String);

    /// Presses and releases in order, away from the main thread: sending keys can wait.
    fn press(drawn: Option<Drawn>, key: String) {
        static QUEUE: OnceLock<Mutex<std::sync::mpsc::Sender<PressJob>>> = OnceLock::new();
        let queue = QUEUE.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<PressJob>();
            spawn("patty-float-press", move || {
                for (drawn, key) in rx {
                    if let Some(shared) = CTX.get().and_then(|c| c.shared.upgrade()) {
                        let on = drawn.is_some();
                        let (sheet, preset) = drawn.unwrap_or((COMMON_PROFILE.into(), None));
                        shared.on_screen_press(&sheet, &key, on, preset.as_deref());
                    }
                }
            });
            Mutex::new(tx)
        });
        let sent = queue
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send((drawn, key));
        if let Err(e) = sent {
            eprintln!("Patty: could not press from the cheat sheet: {e}");
        }
    }

    /// Side of the bottom right corner that resizes instead of moving.
    const CORNER: f64 = 28.0;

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
                self.set_hover(false);
            }

            #[unsafe(method(drawRect:))]
            fn draw_rect(&self, _dirty: NSRect) {
                self.draw_edge();
                self.draw_pressed();
                if !self.ivars().hover.get() {
                    return;
                }
                let right = self.bounds().size.width;
                NSColor::colorWithWhite_alpha(0.25, 0.9).setStroke();
                let path = NSBezierPath::bezierPath();
                path.setLineWidth(2.0);
                path.setLineCapStyle(NSLineCapStyle::Round);
                for k in [6.0, 12.0, 18.0] {
                    path.moveToPoint(NSPoint::new(right - k, 3.0));
                    path.lineToPoint(NSPoint::new(right - 3.0, k));
                }
                path.stroke();
            }

            #[unsafe(method(mouseDown:))]
            fn mouse_down(&self, event: &NSEvent) {
                let Some(window) = self.window() else { return };
                let p = event.locationInWindow();
                let d = self.ivars();
                d.moving.set(false);
                // Clicking does not make Patty active, so AppKit would leave it below the others.
                if let Some(window) = self.window() {
                    window.orderFrontRegardless();
                }
                if self.press_at(p) {
                    return;
                }
                d.moving.set(true);
                d.resizing
                    .set(p.x > self.bounds().size.width - CORNER && p.y < CORNER);
                d.start.set(NSEvent::mouseLocation());
                d.frame.set(window.frame());
            }

            #[unsafe(method(mouseDragged:))]
            fn mouse_dragged(&self, _event: &NSEvent) {
                let Some(window) = self.window() else { return };
                let d = self.ivars();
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
                    report(change(|s| s.opacity = v));
                }
            }

            #[unsafe(method(pickButtons:))]
            fn pick_buttons(&self, _item: &NSMenuItem) {
                report(change(|s| s.buttons = !s.buttons));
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

        /// Presses the control at `p`, if the picture is used as buttons and there is one. The presets
        /// can always be picked.
        fn press_at(&self, p: NSPoint) -> bool {
            // Left over if the mouse button going up was never seen.
            self.release();
            let d = self.ivars();
            let size = self.bounds().size;
            if size.width <= 0.0 || size.height <= 0.0 {
                return false;
            }
            let (x, y) = (p.x / size.width, 1.0 - p.y / size.height);
            let works = |h: &&Hit| (d.buttons.get() || h.picks_set()) && h.contains(x, y);
            let Some(hit) = d.hits.borrow().iter().find(works).cloned() else {
                return false;
            };
            press(Some(d.drawn.borrow().clone()), hit.key.clone());
            d.pressed.replace(Some(hit));
            d.held.set(true);
            self.setNeedsDisplay(true);
            true
        }

        fn release(&self) {
            let d = self.ivars();
            if !d.held.replace(false) {
                return;
            }
            if let Some(hit) = d.pressed.borrow().as_ref() {
                press(None, hit.key.clone());
            }
            spawn("patty-float-release", || {
                std::thread::sleep(Duration::from_millis(90));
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

        /// Shows that the buttons can be pressed. Always the same width, whatever the size.
        fn draw_edge(&self) {
            const WIDTH: f64 = 3.0;
            let d = self.ivars();
            let edge = d.edge.borrow();
            let Some(e) = edge.as_ref().filter(|_| d.buttons.get()) else {
                return;
            };
            let size = self.bounds().size;
            let rect = NSRect::new(
                NSPoint::new(
                    e.x * size.width + WIDTH / 2.0,
                    (1.0 - e.y - e.h) * size.height + WIDTH / 2.0,
                ),
                NSSize::new(e.w * size.width - WIDTH, e.h * size.height - WIDTH),
            );
            let r = (e.r * size.width - WIDTH / 2.0).max(0.0);
            let part = |shift: u32| f64::from(e.color >> shift & 0xFF) / 255.0;
            NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), 1.0).setStroke();
            let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r);
            path.setLineWidth(WIDTH);
            path.stroke();
        }

        fn draw_pressed(&self) {
            let Some(hit) = self.ivars().pressed.borrow().clone() else {
                return;
            };
            let size = self.bounds().size;
            let rect = NSRect::new(
                NSPoint::new(hit.x * size.width, (1.0 - hit.y - hit.h) * size.height),
                NSSize::new(hit.w * size.width, hit.h * size.height),
            );
            let r = hit.r * size.width;
            NSColor::colorWithWhite_alpha(0.0, 0.32).setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r).fill();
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
            for v in (OPACITY_MIN..=OPACITY_MAX).rev().step_by(10) {
                self.add_item(
                    &sub,
                    &format!("{v}%"),
                    sel!(pickOpacity:),
                    isize::from(v),
                    v == settings.opacity,
                );
            }
            let parent = NSMenuItem::new(mtm);
            parent.setTitle(&NSString::from_str("不透明度"));
            parent.setSubmenu(Some(&sub));
            menu.addItem(&parent);
            self.add_item(
                &menu,
                "ボタンを押せるようにする",
                sel!(pickButtons:),
                0,
                settings.buttons,
            );
            self.add_item(
                &menu,
                "常に最前面に表示",
                sel!(pickFront:),
                0,
                settings.front,
            );
            self.add_item(&menu, "隠す", sel!(pickOff:), 0, false);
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
    use super::{OPACITY_MAX, OPACITY_MIN, beside};

    pub const CMD_DEVICE_BASE: u32 = 1000;
    pub const CMD_OPACITY_BASE: u32 = 2000;
    pub const CMD_FRONT: u32 = 3001;
    pub const CMD_HIDE: u32 = 3002;
    pub const CMD_BUTTONS: u32 = 3003;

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

    /// Converts straight RGBA8 pixels to premultiplied BGRA8 for Win32 `UpdateLayeredWindow`,
    /// optionally compositing the 3-line bottom-right resize grip when hovered.
    pub fn rgba_to_premultiplied_bgra(
        rgba: &[u8],
        width: u32,
        height: u32,
        draw_grip: bool,
        scale: f64,
    ) -> Vec<u8> {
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
        if draw_grip && width > 0 && height > 0 {
            let s = scale.clamp(0.5, 4.0);
            let half_thick = (0.75 * s).max(0.75);
            let offsets = [3.0 * s, 7.0 * s, 11.0 * s];
            let max_span = (13.0 * s).ceil() as i32;
            let x0 = (width as i32 - max_span).max(0);
            let y0 = (height as i32 - max_span).max(0);
            let w_f = width as f64;
            let h_f = height as f64;
            for y in y0..height as i32 {
                for x in x0..width as i32 {
                    let px = x as f64 + 0.5;
                    let py = y as f64 + 0.5;
                    let mut cov = 0.0f64;
                    for &d in &offsets {
                        // Diagonal segment from (w - d, h - 1) to (w - 1, h - d), where
                        // (w - px) + (h - py) == d + 1 and both coordinates lie inside the corner.
                        let rx = w_f - px;
                        let ry = h_f - py;
                        if rx >= 1.0 && ry >= 1.0 && rx <= d && ry <= d {
                            let dist = ((rx + ry) - (d + 1.0)).abs() / std::f64::consts::SQRT_2;
                            if dist < half_thick + 0.7 {
                                let c = ((half_thick + 0.7 - dist) / 0.7).clamp(0.0, 1.0);
                                cov = cov.max(c);
                            }
                        }
                    }
                    if cov > 0.0 {
                        let idx = ((y as u32 * width + x as u32) * 4) as usize;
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
                }
            }
        }
        out
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::win_math::{
        CMD_BUTTONS, CMD_DEVICE_BASE, CMD_FRONT, CMD_HIDE, CMD_OPACITY_BASE, MenuAction, WinRect,
        decode_menu_cmd, is_pen_or_touch_extra_info, is_shell_tray_class, opacity_to_alpha,
        place_beside, place_window, rgba_to_premultiplied_bgra, should_end_drag_on_timer,
        should_ignore_foreground_switch,
    };
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::{Mutex, MutexGuard, OnceLock, Weak};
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

    const CORNER: f64 = 24.0;
    const CLASS_NAME: &str = "PattyFloatWindow";
    const DRAG_TIMER_ID: usize = 1;

    use crate::float_cache::{self, Image};

    struct Inner {
        settings: Settings,
        devices: Vec<Device>,
        images: HashMap<(String, String), Image>,
        generation: u64,
        profile: String,
        /// Where the MASTER knob of the FM-1 is (A-07), and what is picked on the other devices.
        sides: super::Sides,
        /// Just turned on, and no other app has come to the front since.
        opening: bool,
        /// The profile open on the page when it was turned on there.
        wanted: Option<String>,
        /// External foreground HWND when the sheet opened, so returning focus to the same window
        /// (after closing a tray or right-click menu) does not leave `opening`.
        opened_fg: Option<isize>,
    }

    impl Inner {
        /// The picture of this device: that of the preset in use, where the profile has it.
        fn picture(&self, device: &str) -> (String, String) {
            (self.sides.sheets(&self.profile, device).into_iter())
                .map(|sheet| (device.to_string(), sheet))
                .find(|key| self.images.contains_key(key))
                .unwrap_or_else(|| (device.to_string(), self.profile.clone()))
        }

        fn shown_devices(&self) -> Vec<String> {
            self.settings.shown(&self.devices)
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
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        opacity: u8,
        draw_grip: bool,
        buttons: bool,
        edge: Option<Edge>,
        pressed: Option<Hit>,
    }

    /// The window of one device.
    struct Ui {
        device: String,
        hwnd: HWND,
        shown: Option<u64>,
        decoded: Option<Arc<image::RgbaImage>>,
        hits: Vec<Hit>,
        edge: Option<Edge>,
        drawn: Drawn,
        buttons: bool,
        pressed: Option<Hit>,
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
        fn paint_job(&self) -> Option<PaintJob> {
            Some(PaintJob {
                hwnd: self.hwnd,
                decoded: Arc::clone(self.decoded.as_ref()?),
                x: self.x,
                y: self.y,
                width: self.width,
                height: self.height,
                opacity: self.opacity,
                draw_grip: self.hovered,
                buttons: self.buttons,
                edge: self.edge.clone(),
                pressed: self.pressed.clone(),
            })
        }
    }

    /// The picture and key of a press; no picture for a release.
    type PressJob = (Option<Drawn>, String);

    /// Presses and releases in order, away from the main thread: sending keys can wait.
    fn press(drawn: Option<Drawn>, key: String) {
        static QUEUE: OnceLock<Mutex<std::sync::mpsc::Sender<PressJob>>> = OnceLock::new();
        let queue = QUEUE.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<PressJob>();
            spawn("patty-float-press", move || {
                for (drawn, key) in rx {
                    if let Some(shared) = CTX.get().and_then(|c| c.shared.upgrade()) {
                        let on = drawn.is_some();
                        let (sheet, preset) = drawn.unwrap_or((COMMON_PROFILE.into(), None));
                        shared.on_screen_press(&sheet, &key, on, preset.as_deref());
                    }
                }
            });
            Mutex::new(tx)
        });
        let sent = queue
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send((drawn, key));
        if let Err(e) = sent {
            eprintln!("Patty: could not press from the cheat sheet: {e}");
        }
    }

    thread_local! {
        static UI: RefCell<Vec<Ui>> = const { RefCell::new(Vec::new()) };
        static FRONT_HOOK: Cell<HWINEVENTHOOK> = const { Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) };
        /// Whether a sheet is shown, and so follows the app in front.
        static SHEETS: Cell<bool> = const { Cell::new(false) };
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
            .ok_or_else(|| "チートシートの準備ができていません".into())
    }

    fn lock(c: &Ctx) -> MutexGuard<'_, Inner> {
        c.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn init(app: &AppHandle, shared: &Arc<Shared>, dir: &std::path::Path) {
        let path = dir.join("float.json");
        let (mut devices, images) = float_cache::load(&dir.join("float-cache"));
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
                generation: images.len() as u64,
                images,
                profile: COMMON_PROFILE.into(),
                sides: super::Sides::now(shared),
                opening: false,
                wanted: None,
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
            let raw = serde_json::to_vec_pretty(&next);
            (next, raw)
        };
        let saved = raw.map_err(|e| e.to_string()).and_then(|raw| {
            crate::memo::keep_unread(&c.path, &mut unread)?;
            crate::write_atomic(&c.path, &raw)
        });
        if let Err(e) = saved {
            eprintln!("Patty: could not save float.json: {e}");
        }
        Some(next)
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
        edge: Option<Edge>,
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
                edge,
                drawn_as,
            };
            float_cache::save(&c.path.with_file_name("float-cache"), &key, &image);
            inner.images.insert(key, image);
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

    fn foreground_is_own_process() -> bool {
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

    /// The MASTER knob is on another side, or another preset was picked: its picture.
    pub fn side_changed() {
        let Some(c) = CTX.get() else { return };
        // The knob is heard on the thread of the keys, which must not wait while pictures are saved.
        spawn("patty-float-side", move || {
            // One after the other, so that the last one stays.
            let _turn = super::SIDE_TURN.lock().unwrap_or_else(|p| p.into_inner());
            let Some(shared) = c.shared.upgrade() else {
                return;
            };
            let sides = super::Sides::now(&shared);
            lock(c).sides = sides;
            refresh(c);
        });
    }

    /// Finds the profile of the app in front the same way a pressed control does, off the main thread.
    /// Patty itself coming to the front changes nothing.
    fn follow_front_app(delay: Duration) {
        let Some(c) = CTX.get() else { return };
        if !lock(c).settings.on {
            return;
        }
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
                inner.opening = false;
                inner.opened_fg = None;
                inner.profile = profile;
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
            hits: Vec::new(),
            edge: None,
            drawn: (COMMON_PROFILE.to_string(), None),
            buttons: false,
            pressed: None,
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
        if let Some(hit) = ui.pressed.take() {
            press(None, hit.key);
        }
        if !ui.hwnd.is_invalid() {
            let _ = unsafe { KillTimer(Some(ui.hwnd), DRAG_TIMER_ID) };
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
        let src_img = job.decoded.as_ref();
        let w = job.width.max(1) as u32;
        let h = job.height.max(1) as u32;
        let resized = if src_img.width() == w && src_img.height() == h {
            src_img.clone()
        } else {
            image::imageops::resize(src_img, w, h, image::imageops::FilterType::Triangle)
        };
        let rounded_rect_sdf = |px: f64, py: f64, cx: f64, cy: f64, hw: f64, hh: f64, r: f64| {
            let r = r.clamp(0.0, hw.min(hh));
            let qx = (px - cx).abs() - (hw - r);
            let qy = (py - cy).abs() - (hh - r);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
        };
        let scale = window_scale(job.hwnd);
        let mut bgra = rgba_to_premultiplied_bgra(resized.as_raw(), w, h, job.draw_grip, scale);
        let wf = f64::from(w);
        let hf = f64::from(h);
        let wi = w as i32;
        let hi = h as i32;
        if job.buttons
            && let Some(edge) = &job.edge
        {
            let stroke = 3.0 * scale;
            let cx = (edge.x + edge.w * 0.5) * wf;
            let cy = (edge.y + edge.h * 0.5) * hf;
            let hw = (edge.w * wf - stroke).max(0.0) * 0.5;
            let hh = (edge.h * hf - stroke).max(0.0) * 0.5;
            let rad = (edge.r * wf - stroke * 0.5).max(0.0);
            let x0 = ((edge.x * wf).floor() as i32 - 2).max(0);
            let y0 = ((edge.y * hf).floor() as i32 - 2).max(0);
            let x1 = (((edge.x + edge.w) * wf).ceil() as i32 + 2).min(wi);
            let y1 = (((edge.y + edge.h) * hf).ceil() as i32 + 2).min(hi);
            let sr = f64::from((edge.color >> 16) & 0xff);
            let sg = f64::from((edge.color >> 8) & 0xff);
            let sb = f64::from(edge.color & 0xff);
            for py in y0..y1 {
                let pfy = f64::from(py) + 0.5;
                for px in x0..x1 {
                    let pfx = f64::from(px) + 0.5;
                    let d = rounded_rect_sdf(pfx, pfy, cx, cy, hw, hh, rad);
                    let cov = (0.5 - (d.abs() - stroke * 0.5)).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let inv = 1.0 - cov;
                        let idx = ((py as u32 * w + px as u32) * 4) as usize;
                        bgra[idx] = (sb * cov + f64::from(bgra[idx]) * inv).round() as u8;
                        bgra[idx + 1] = (sg * cov + f64::from(bgra[idx + 1]) * inv).round() as u8;
                        bgra[idx + 2] = (sr * cov + f64::from(bgra[idx + 2]) * inv).round() as u8;
                        bgra[idx + 3] =
                            (255.0 * cov + f64::from(bgra[idx + 3]) * inv).round() as u8;
                    }
                }
            }
        }
        if let Some(hit) = &job.pressed {
            let cx = (hit.x + hit.w * 0.5) * wf;
            let cy = (hit.y + hit.h * 0.5) * hf;
            let hw = hit.w * wf * 0.5;
            let hh = hit.h * hf * 0.5;
            let rad = hit.r * wf;
            let x0 = ((hit.x * wf).floor() as i32 - 1).max(0);
            let y0 = ((hit.y * hf).floor() as i32 - 1).max(0);
            let x1 = (((hit.x + hit.w) * wf).ceil() as i32 + 1).min(wi);
            let y1 = (((hit.y + hit.h) * hf).ceil() as i32 + 1).min(hi);
            for py in y0..y1 {
                let pfy = f64::from(py) + 0.5;
                for px in x0..x1 {
                    let pfx = f64::from(px) + 0.5;
                    let d = rounded_rect_sdf(pfx, pfy, cx, cy, hw, hh, rad);
                    let a = (0.5 - d).clamp(0.0, 1.0) * 0.32;
                    if a > 0.0 {
                        let inv = 1.0 - a;
                        let idx = ((py as u32 * w + px as u32) * 4) as usize;
                        bgra[idx] = (f64::from(bgra[idx]) * inv).round() as u8;
                        bgra[idx + 1] = (f64::from(bgra[idx + 1]) * inv).round() as u8;
                        bgra[idx + 2] = (f64::from(bgra[idx + 2]) * inv).round() as u8;
                        bgra[idx + 3] = (255.0 * a + f64::from(bgra[idx + 3]) * inv).round() as u8;
                    }
                }
            }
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
        edge: Option<Edge>,
        drawn: Drawn,
    }

    struct Sheet {
        device: String,
        generation: u64,
        /// Only when the window does not show it yet.
        new: Option<NewSheet>,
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
                        edge: img.edge.clone(),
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
                edge,
                drawn,
            }) => Some((Arc::new(decode(&png)?), hits, edge, drawn)),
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
            if let Some((rgba, hits, edge, drawn)) = decoded {
                ui.ratio = f64::from(rgba.height()) / f64::from(rgba.width());
                ui.decoded = Some(rgba);
                ui.hits = hits;
                ui.edge = edge;
                ui.drawn = drawn;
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
            ui.opacity = settings.opacity;
            if ui.buttons != settings.buttons {
                ui.buttons = settings.buttons;
                if !ui.buttons
                    && let Some(hit) = ui.pressed.take()
                {
                    press(None, hit.key);
                }
            }
            let front_changed = ui.front != settings.front;
            ui.front = settings.front;
            let changed = opened || redrawn || look(ui) != before;
            let job = if changed { ui.paint_job() } else { None };
            let new_place = (opened && !settings.places.contains_key(&device)).then(|| Place {
                x: f64::from(ui.x),
                top: f64::from(ui.y),
                width: f64::from(ui.width),
            });
            Some((ui.hwnd, front_changed, ui.front, job, new_place))
        });

        if let Some((hwnd, front_changed, front, job, new_place)) = actions {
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
        let corner = (CORNER * window_scale(hwnd)).round() as i32;
        screen_pt.x >= rc.right - corner && screen_pt.y >= rc.bottom - corner
    }

    fn show_context_menu(hwnd: HWND) {
        let Some(c) = CTX.get() else { return };
        let (settings, devices) = {
            let inner = lock(c);
            (inner.settings.clone(), inner.devices.clone())
        };
        let shown = settings.shown(&devices);
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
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
                        | if v == settings.opacity {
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
                let parent_label = wide("不透明度");
                let _ = AppendMenuW(
                    menu,
                    MF_POPUP,
                    sub.0 as usize,
                    PCWSTR(parent_label.as_ptr()),
                );
                sub_menu = Some(sub);
            }
            let buttons_label = wide("ボタンを押せるようにする");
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
            let front_label = wide("常に最前面に表示");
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
            let hide_label = wide("隠す");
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
                    let _ = change(|s| s.opacity = v);
                }
                MenuAction::ToggleButtons => {
                    let _ = change(|s| s.buttons = !s.buttons);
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
                    let paint = if !ui.hovered {
                        ui.hovered = true;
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
                        if !is_in_corner(hwnd, pt) {
                            let w = f64::from(rc.right - rc.left);
                            let h = f64::from(rc.bottom - rc.top);
                            let pressed_job = if w > 0.0 && h > 0.0 {
                                let fx = f64::from(pt.x - rc.left) / w;
                                let fy = f64::from(pt.y - rc.top) / h;
                                with_ui(hwnd, |slot| {
                                    let ui = slot?;
                                    let works = |h: &&Hit| {
                                        (ui.buttons || h.picks_set()) && h.contains(fx, fy)
                                    };
                                    let hit = ui.hits.iter().find(works)?.clone();
                                    press(Some(ui.drawn.clone()), hit.key.clone());
                                    ui.pressed = Some(hit);
                                    ui.paint_job()
                                })
                            } else {
                                None
                            };
                            if let Some(job) = pressed_job {
                                unsafe {
                                    SetCapture(hwnd);
                                }
                                paint_layered(&job);
                                return LRESULT(0);
                            }
                        }
                        let kind = if is_in_corner(hwnd, pt) {
                            DragKind::Resize
                        } else {
                            DragKind::Move
                        };
                        let extra = unsafe { GetMessageExtraInfo() }.0 as usize;
                        let trust_async_key = !is_pen_or_touch_extra_info(extra);
                        let saw_async_down = primary_mouse_button_down();
                        let started = with_ui(hwnd, |slot| {
                            let Some(ui) = slot else {
                                return false;
                            };
                            ui.drag = Some(DragState {
                                kind,
                                start_cursor: pt,
                                start_rect: rc,
                                trust_async_key,
                                saw_async_down,
                            });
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
                        Paint(PaintJob),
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
                                    ui.paint_job().map_or(TickAction::None, TickAction::Paint)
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
                let release_job = with_ui(hwnd, |slot| {
                    let ui = slot?;
                    let hit = ui.pressed.take()?;
                    press(None, hit.key);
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
        CMD_BUTTONS, CMD_DEVICE_BASE, CMD_FRONT, CMD_HIDE, CMD_OPACITY_BASE, MenuAction, WinRect,
        decode_menu_cmd, is_pen_or_touch_extra_info, opacity_to_alpha, overlaps_work_area,
        place_beside, place_window, rgba_to_premultiplied_bgra, should_end_drag_on_timer,
        should_ignore_foreground_switch,
    };
    use super::*;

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
        // What is only in another preset counts too.
        let mut second = Config::default();
        second
            .profiles
            .push(profile("Second", &["@top:smc-1/pad.1"]));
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
    fn windows_premultiplied_bgra_and_grip_and_menu_commands() {
        // Straight RGBA: (255, 128, 0, 128) -> premultiplied BGRA: (0, 64, 128, 128).
        let bgra = rgba_to_premultiplied_bgra(&[255, 128, 0, 128], 1, 1, false, 1.0);
        assert_eq!(bgra, vec![0, 64, 128, 128]);

        // Hover grip paints into the bottom-right corner on a transparent canvas.
        let canvas = vec![0u8; 32 * 32 * 4];
        let with_grip = rgba_to_premultiplied_bgra(&canvas, 32, 32, true, 1.0);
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
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn the_sheet_shows_where_the_knob_is() {
        let (l, t, r) = (Preset::Left, Preset::Top, Preset::Right);
        let sets = ActionSets {
            on: [t, r].into(),
            off: [l].into(),
            home: Some(l),
            ..Default::default()
        };
        let mut sides = Sides {
            knob: Some(l),
            picked: Default::default(),
            sets: BTreeMap::from([("p".to_string(), BTreeMap::from([("fm1".to_string(), sets)]))]),
        };
        // Left is off: the sheet with the knob there, or that of the set in use, or the first.
        assert_eq!(sides.sheets("p", "fm1"), ["@left:p", "@top:p", "p"]);
        sides.knob = Some(r);
        assert_eq!(sides.sheets("p", "fm1"), ["@right:p", "@right:p", "p"]);
        sides.knob = None;
        assert_eq!(sides.sheets("p", "fm1"), ["@top:p", "@top:p", "p"]);
        // On, the first one has no mark.
        sides.knob = Some(l);
        let sets = sides.sets.get_mut("p").unwrap().get_mut("fm1").unwrap();
        sets.off.clear();
        assert_eq!(sides.sheets("p", "fm1")[0], "p");
        // Neither do other profiles and devices.
        assert_eq!(sides.sheets("q", "fm1")[0], "q");
        assert_eq!(sides.sheets("p", "smc-1")[0], "p");
    }
}
