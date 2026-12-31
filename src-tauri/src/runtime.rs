//! The running part: settings, note lookup and the engine behind one lock, plus the timer
//! thread that fires long presses. MIDI comes in on midir's threads; key events go out from here.

use crate::i18n::t;
use crate::tf;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::MainEvents;
use serde::Serialize;
use tauri::AppHandle;

use crate::actions::{Executor, PattyInFront, RunContext};
use crate::config::{self, Binding, COMMON_PROFILE, Config, Instance, Profile};
use crate::engine::{Effect, Engine, Fired, KeyEvent, half_of};
use crate::layouts::{self, Found, Index};
use crate::master::{self, Lever, MasterSwitch};
use crate::menus;
use crate::modtap;
use crate::sender;

/// Where a press comes from: the same control can be down in both places at once.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Device,
    Screen,
}

/// What was pressed on the cheat sheet: whether it was the half of the long press.
#[derive(Clone, Copy)]
struct OnScreen {
    long: bool,
}

/// The profile and the binding a press was looked up as.
#[derive(Clone, Debug, PartialEq)]
struct PressedAs {
    profile: String,
    /// The binding came from `common`.
    from_common: bool,
    /// The key in the preset that was in use: `@left:fm1/btn.FX`.
    key: String,
}

pub struct Runtime {
    pub config: Config,
    path: PathBuf,
    index: Index,
    engine: Engine,
    /// Active profile in use (updated from the frontmost application when app-specific profiles exist).
    profile: String,
    /// A window of Patty was in front at the last press: only what types nothing into it runs then.
    patty_in_front: bool,
    /// The profile that is open on the page, as it was last told.
    open_profile: Option<String>,
    /// What each currently held / pending control was pressed as.
    pressed_as: HashMap<String, PressedAs>,
    /// The MASTER knob of the FM-1 (master.rs).
    lever: Lever,
    /// Where each control is down; it is let go of when the last one is.
    down: HashMap<String, HashSet<Source>>,
    /// The MIDI port each control was last pressed on, to let go of it when the device is unplugged.
    ports: HashMap<String, String>,
    /// What each held note on a port was pressed as: its release goes to the same control even
    /// when the port has learnt its unit in between (and would now be looked up elsewhere).
    /// Keyed by the port's OS id (two units of one model share a name); the name is kept for
    /// letting go on unplug, which names ports.
    held_notes: HashMap<(String, u8, u8), (String, String)>,
    /// True when the initial `config.json` failed to load; prevents background writes (such as
    /// `take_close_hint`) from silently overwriting a broken file before the user explicitly saves.
    load_failed: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FiredEvent {
    binding_key: String,
    profile: String,
    what: &'static str,
    error: Option<String>,
    /// The error is for the log only: nothing is shown for it.
    quiet: bool,
}

pub struct Shared {
    pub rt: Mutex<Runtime>,
    wake: Condvar,
    /// Set while the app quits or is replaced: a key pressed then would stay down.
    stopped: AtomicBool,
    app: AppHandle,
    executor: Executor,
}

impl Runtime {
    pub fn load(path: PathBuf) -> (Runtime, Option<String>) {
        let (config, problem) = match config::load(&path) {
            Ok(c) => (c, None),
            // A broken file is kept as it is (not overwritten) until the user changes something.
            Err(e) => (Config::default(), Some(e)),
        };
        let load_failed = problem.is_some();
        let index = Index::new(layouts::built_in(), &config.devices);
        (
            Runtime {
                config,
                path,
                index,
                engine: Engine::default(),
                profile: COMMON_PROFILE.into(),
                patty_in_front: false,
                open_profile: None,
                pressed_as: HashMap::new(),
                lever: Lever::default(),
                down: HashMap::new(),
                ports: HashMap::new(),
                held_notes: HashMap::new(),
                load_failed,
            },
            problem,
        )
    }

    #[cfg(test)]
    fn binding_with_source(&self, key: &str) -> Option<(Binding, bool)> {
        self.config
            .effective_binding_with_source(&self.profile, &self.pressed_now(key).key)
    }

    /// Whether a picture shows what a press in it runs. It does not from when the settings changed
    /// which preset is used until it is drawn again.
    fn runs_as_drawn(&self, profile: &str, device: &str, drawn_as: Option<&str>) -> bool {
        let preset = self.config.profile(profile).and_then(|p| p.preset(device));
        drawn_as.is_none_or(|drawn| drawn == config::key_in(preset, device))
    }

    /// How a control that is pressed or let go of now is known.
    fn pressed_now(&self, key: &str) -> PressedAs {
        let profile = self.config.profile(&self.profile);
        let preset = profile.and_then(|p| p.preset(config::device_of(key)));
        PressedAs {
            profile: self.profile.clone(),
            from_common: self.profile == COMMON_PROFILE,
            key: config::key_in(preset, key),
        }
    }

    /// False while the control is already down somewhere else, so one press does not run twice.
    fn mark_down(&mut self, key: &str, source: Source) -> bool {
        let sources = self.down.entry(key.to_string()).or_default();
        let elsewhere = sources.iter().any(|s| *s != source);
        sources.insert(source);
        !elsewhere
    }

    /// Forgets a press on the screen whose end was never seen; the device would be ignored for it.
    fn drop_stale_screen(&mut self, key: &str, mouse_down: impl Fn() -> bool) {
        if let Some(sources) = self.down.get_mut(key)
            && sources.contains(&Source::Screen)
            && !mouse_down()
        {
            sources.remove(&Source::Screen);
        }
    }

    /// False while the control is still down somewhere else.
    fn mark_up(&mut self, key: &str, source: Source) -> bool {
        let Some(sources) = self.down.get_mut(key) else {
            return true;
        };
        sources.remove(&source);
        if !sources.is_empty() {
            return false;
        }
        self.down.remove(key);
        true
    }

    fn has_app_profiles(&self) -> bool {
        self.config.profiles.iter().any(|p| p.id != COMMON_PROFILE)
    }

    fn resolve_profile_for_app(&self, front_app: Option<&str>) -> String {
        if let Some(app_name) = front_app
            && let Some(p) = self.config.profile_for_app(app_name)
        {
            return p.id.clone();
        }
        COMMON_PROFILE.into()
    }

    /// The profile a press runs from: the one of the app in front, or while the settings are used the one they show.
    fn profile_to_run(&self, front_app: Option<&str>, page_in_use: bool) -> String {
        (self.open_profile.clone().filter(|_| page_in_use))
            .filter(|id| self.config.profile(id).is_some())
            .unwrap_or_else(|| self.resolve_profile_for_app(front_app))
    }

    fn commit(&mut self, next: Config) -> Result<(), String> {
        if self.load_failed && self.path.exists() {
            let bak = self.path.with_extension("json.broken.bak");
            if let Some(dir) = bak.parent() {
                std::fs::create_dir_all(dir).map_err(
                    |e| tf!("設定フォルダを作成できませんでした ({}): {e}", dir.display(); e = e),
                )?;
            }
            std::fs::copy(&self.path, &bak).map_err(
                |e| tf!("読み込めなかったファイルのバックアップを作成できませんでした: {e}"; e = e),
            )?;
        }
        config::save(&self.path, &next)?;
        self.config = next;
        self.index = Index::new(layouts::built_in(), &self.config.devices);
        self.load_failed = false;
        Ok(())
    }

    /// The name typed over the sample in the WIP image. A name that is already set stays, and is what comes back.
    fn name_wip_account(&mut self, name: &str) -> Result<String, String> {
        let set = config::clean_account_name(&self.config.wip_account_name);
        let name = config::clean_account_name(name.trim());
        if !set.trim().is_empty() || name.is_empty() {
            return Ok(set);
        }
        let mut next = self.config.clone();
        next.wip_account_name = name.clone();
        self.commit(next)?;
        Ok(name)
    }

    /// Ties a device to the unit it is from now on.
    fn bind_unit(&mut self, device: &str, unit: &str) -> Result<(), String> {
        if self.load_failed {
            // Only what the user changes replaces a file that could not be read.
            return Err(t("設定ファイルを読み込めていません").into());
        }
        let mut next = self.config.clone();
        let d = next
            .devices
            .iter_mut()
            .find(|d| d.id == device)
            .ok_or(t("デバイスが見つかりません"))?;
        d.unit = Some(unit.to_string());
        next.forget_declined_devices();
        self.commit(next)
    }

    /// Remembers a unit or a model the user did not want added, so it is not asked about again.
    fn decline(&mut self, unit: Option<String>, layout: Option<String>) -> Result<(), String> {
        fn keep(list: &mut Vec<String>, value: Option<String>) {
            let Some(value) = value else { return };
            list.retain(|v| *v != value);
            list.push(value);
            let over = list.len().saturating_sub(config::DECLINED_MAX);
            list.drain(..over);
        }
        let mut next = self.config.clone();
        keep(&mut next.declined_units, unit);
        keep(&mut next.declined_layouts, layout);
        next.validate()?;
        if self.load_failed {
            // Only what the user changes replaces a file that could not be read.
            self.config = next;
            return Ok(());
        }
        self.commit(next)
    }

    /// Whether the file could not be read, and nothing was saved since.
    pub fn load_failed(&self) -> bool {
        self.load_failed
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    fn with_bindings(
        &self,
        profile: Option<String>,
        updates: HashMap<String, Option<Binding>>,
    ) -> Result<Config, String> {
        let mut next = self.config.clone();
        let bindings = &mut next
            .profile_mut(profile.as_deref().unwrap_or(COMMON_PROFILE))
            .ok_or(t("プロファイルが見つかりません"))?
            .bindings;
        for (key, binding) in updates {
            if let Some(b) = binding {
                config::validate_binding(&key, &b)?;
                if !b.is_empty() {
                    bindings.insert(key, b);
                    continue;
                }
            }
            bindings.remove(&key);
        }
        Ok(next)
    }
}

/// What is left of a button while a window of Patty is in front, if anything.
fn over_patty(mut b: Binding) -> Option<Binding> {
    b.press = b.press.filter(config::Action::runs_over_patty);
    b.long_press = b.long_press.filter(config::Action::runs_over_patty);
    (b.press.is_some() || b.long_press.is_some()).then_some(b)
}

impl Shared {
    pub fn new(app: AppHandle, rt: Runtime) -> Arc<Shared> {
        let err_app = app.clone();
        let executor = Executor::start(Box::new(move |key, e| {
            let _ = err_app.emit_main(
                "fired",
                FiredEvent {
                    binding_key: key.to_string(),
                    profile: COMMON_PROFILE.into(),
                    what: "error",
                    quiet: crate::displays::is_quiet(e),
                    error: Some(e.to_string()),
                },
            );
        }));
        let shared = Arc::new(Shared {
            rt: Mutex::new(rt),
            wake: Condvar::new(),
            stopped: AtomicBool::new(false),
            app,
            executor,
        });
        let s = shared.clone();
        thread::Builder::new()
            .name("patty-long-press".into())
            .spawn(move || s.timer_loop())
            .expect("failed to start the long-press timer");
        shared
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Runtime> {
        // A panic while holding the lock must not stop the input from working.
        self.rt.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The profile used while this app is in front.
    pub fn profile_for_app(&self, app_name: &str) -> String {
        self.lock().resolve_profile_for_app(Some(app_name))
    }

    /// The page shows this profile.
    pub fn set_open_profile(&self, profile: String) {
        self.lock().open_profile = Some(profile);
    }

    /// The profile the page shows, once it told one that is still there.
    pub fn open_profile(&self) -> Option<String> {
        let rt = self.lock();
        (rt.open_profile.clone()).filter(|id| rt.config.profile(id).is_some())
    }

    /// Called for every note-on / note-off from any port.
    /// `unit`: the one the port belongs to (`PortInfo::unit`).
    pub fn on_note(
        &self,
        port_id: &str,
        port_name: &str,
        unit: Option<&str>,
        channel: u8,
        note: u8,
        on: bool,
    ) {
        // When a control is pressed and app-specific profiles are configured, check the frontmost app outside the lock.
        let front_app = if on && self.lock().has_app_profiles() {
            menus::app_in_use()
        } else {
            None
        };
        let memo = on && crate::memo::is_in_front();
        let page_in_use = on && crate::float::page_in_use(&self.app, memo);
        let patty_in_front = page_in_use && !memo;
        let mut rt = self.lock();
        if on {
            rt.patty_in_front = patty_in_front;
            rt.profile = rt.profile_to_run(front_app.as_deref(), page_in_use);
        } else if let Some(key) = rt
            .held_notes
            .remove(&(port_id.to_string(), channel, note))
            .map(|(_, key)| key)
        {
            self.press(rt, key, false, false, Source::Device, None);
            return;
        }
        let hit = match rt.index.find(port_name, unit, channel, note) {
            Found::Hit(hit) => hit,
            Found::Bind(device, hit) => {
                // F-01: the first signal of a unit ties it to the device that waits for one,
                // without asking, and what was pressed runs. Not on a release: nothing is new then.
                if on && let Some(unit) = unit {
                    match rt.bind_unit(&device, unit) {
                        Ok(()) => {
                            let c = &rt.config;
                            let _ = self.app.emit_main(
                                "devices-changed",
                                serde_json::json!({
                                    "devices": c.devices,
                                    "declinedUnits": c.declined_units,
                                    "declinedLayouts": c.declined_layouts,
                                }),
                            );
                        }
                        Err(e) => eprintln!("Patty: could not remember the unit of {device}: {e}"),
                    }
                }
                match hit {
                    Some(hit) => hit,
                    None => return,
                }
            }
            Found::None => return,
        };
        let (key, is_knob) = (hit.binding_key(), hit.is_knob);
        if on && !is_knob {
            rt.ports.insert(key.clone(), port_name.to_string());
            rt.held_notes.insert(
                (port_id.to_string(), channel, note),
                (port_name.to_string(), key.clone()),
            );
        }
        self.press(rt, key, is_knob, on, Source::Device, None);
    }

    /// The MASTER knob is at `value`.
    pub fn on_master(&self, value: u8) {
        let turned = {
            let mut rt = self.lock();
            let what = rt.config.master_switch.unwrap_or(MasterSwitch::FIRST);
            let turn = rt.lever.set(what, value, Instant::now());
            if (rt.lever).moves(value, matches!(turn, Some(master::Turn::Step(_)))) {
                master::moving();
            }
            // Before `rt` is let go of: once the knob is for something else, nothing more comes for `what`.
            if let Some(turn) = turn
                && !self.stopped.load(Ordering::SeqCst)
            {
                master::set_soon(what, turn);
            }
            rt.lever.turned(value)
        };
        if turned.is_some() {
            let _ = self.app.emit_main("master-turned", turned);
        }
    }

    /// Nothing tells where the MASTER knob is any more.
    pub fn forget_master(&self) {
        let known = self.lock().lever.forget();
        master::drop_all();
        if known {
            let _ = self.app.emit_main("master-turned", None::<u8>);
        }
    }

    /// How far the MASTER knob is turned, 0 to 127; `None` while that is not known.
    pub fn master_turn(&self) -> Option<u8> {
        self.lock().lever.turn()
    }

    /// Lets go of what was pressed on ports that are gone; nothing is run for it.
    pub fn release_ports(&self, gone: &[String]) {
        let mut rt = self.lock();
        // B-06: the macros started from the unplugged device stop too.
        let buttons = rt.keys_on_ports(gone);
        let buttons: Vec<&str> = buttons.iter().map(String::as_str).collect();
        self.executor.abort_macros_of_buttons(&buttons);
        // The ones started from the cheat sheet for a button of that device stop as well.
        let devices: Vec<String> = gone
            .iter()
            .flat_map(|port| rt.index.instances_on(port))
            .collect();
        self.executor.abort_macros_of_devices(&devices);
        let released = rt.release_ports(gone);
        let held = rt.engine.held_modifiers();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&held);
        if let Err(e) = sender::post(&released, &held) {
            eprintln!("Patty: could not release the keys of an unplugged device: {e}");
        }
    }

    /// The same as pressing or releasing the control on the device, for the cheat sheet on screen.
    /// `profile` is the one it shows, so what runs is what is written on it.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    /// `drawn_as`: the preset whose actions are in the picture (`Image::drawn_as`).
    /// `long`: the half of the long press. Neither half waits for how long it is held.
    pub fn on_screen_press(
        &self,
        profile: &str,
        key: &str,
        on: bool,
        drawn_as: Option<&str>,
        long: bool,
    ) {
        let patty_in_front = on && crate::float::patty_in_front(&self.app);
        let mut rt = self.lock();
        if on && !rt.runs_as_drawn(profile, config::device_of(key), drawn_as) {
            return; // the new picture is on its way
        }
        if on {
            rt.patty_in_front = patty_in_front;
            rt.profile = profile.to_string();
        }
        let is_knob = key.ends_with(":cw") || key.ends_with(":ccw");
        self.press(
            rt,
            key.to_string(),
            is_knob,
            on,
            Source::Screen,
            Some(OnScreen { long }),
        );
    }

    fn press(
        &self,
        mut rt: std::sync::MutexGuard<'_, Runtime>,
        key: String,
        is_knob: bool,
        on: bool,
        source: Source,
        drawn: Option<OnScreen>,
    ) {
        // Under the lock that `stop_input` takes to let go of the keys.
        if on && self.stopped.load(Ordering::SeqCst) {
            return;
        }
        if !is_knob {
            if source == Source::Device {
                rt.drop_stale_screen(&key, crate::float::mouse_button_down);
            }
            let alone = if on {
                rt.mark_down(&key, source)
            } else {
                rt.mark_up(&key, source)
            };
            if !alone {
                return;
            }
            // B-06: pressing the button of a running macro stops it, and that press runs nothing.
            // The engine never hears of it, so its release runs nothing either.
            if on && self.executor.abort_macros_of(&key) {
                return;
            }
        }
        let ((effects, mut fired), pressed) = if on {
            let mut pressed = rt.pressed_now(&key);
            let long_ms = rt.config.long_press_ms;
            let resolved = rt
                .config
                .effective_binding_with_source(&rt.profile, &pressed.key);
            if let Some((_, common)) = &resolved {
                pressed.from_common = *common;
            }
            let binding = resolved.map(|(b, _)| match drawn {
                Some(d) if !is_knob => half_of(b, d.long),
                _ => b,
            });
            // A shortcut would go to Patty itself: ⌘Q would quit it. The page still selects the control.
            let had_long = binding.as_ref().is_some_and(|b| b.long_press.is_some());
            let binding = if rt.patty_in_front {
                binding.and_then(over_patty)
            } else {
                binding
            };
            let long_is_off = |b: &&Binding| had_long && b.long_press.is_none() && !is_knob;
            let active = rt.engine.is_active(&key);
            let now = Instant::now();
            let out = if let Some(b) = binding.as_ref().filter(long_is_off) {
                rt.engine.wait(&key, b, now, long_ms);
                (vec![], None)
            } else {
                rt.engine
                    .press(&key, binding.as_ref(), is_knob, now, long_ms)
            };
            if !is_knob && !active && binding.is_some() {
                rt.pressed_as.insert(key.clone(), pressed.clone());
            }
            (out, pressed)
        } else {
            let pressed = rt
                .pressed_as
                .remove(&key)
                .unwrap_or_else(|| rt.pressed_now(&key));
            (rt.engine.release(&key), pressed)
        };
        if fired == Some(Fired::Press) && drawn.is_some_and(|d| d.long) {
            fired = Some(Fired::LongPress);
        }
        let held = rt.engine.held_modifiers();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&held);
        if on {
            self.wake.notify_all(); // a long press may have started
        }
        self.send(&key, &pressed, effects, &held, fired);
    }

    /// Hotkeys are posted here and now; other actions go to the executor thread.
    fn send(
        &self,
        key: &str,
        pressed: &PressedAs,
        effects: Vec<Effect>,
        held: &[crate::keymap::Modifier],
        fired: Option<Fired>,
    ) {
        if effects.is_empty() && fired.is_none() {
            return;
        }
        let mut error = None;
        let dedup_key = if matches!(fired, Some(Fired::LongPress)) {
            format!("{key}#long")
        } else {
            key.to_string()
        };
        for effect in effects {
            match effect {
                Effect::Keys(events) => {
                    if let Err(e) = sender::post(&events, held) {
                        error = Some(e);
                    }
                }
                Effect::Run(action) => {
                    let app = self.app.clone();
                    let ctx = RunContext {
                        patty_in_front: Some(PattyInFront::new(move || {
                            crate::float::patty_in_front(&app)
                        })),
                        ..RunContext::for_current_os(pressed.from_common, None)
                    };
                    self.executor.submit_for(key, &dedup_key, action, ctx);
                }
            }
        }
        if let Some(e) = &error {
            eprintln!("Patty: {e}");
        }
        if let Some(f) = fired {
            let what = match f {
                Fired::Press => "press",
                Fired::LongPress => "longPress",
                Fired::HoldStart => "holdStart",
                Fired::HoldEnd => "holdEnd",
            };
            let _ = self.app.emit_main(
                "fired",
                FiredEvent {
                    binding_key: pressed.key.clone(),
                    profile: pressed.profile.clone(),
                    what,
                    quiet: error.as_deref().is_some_and(crate::displays::is_quiet),
                    error,
                },
            );
        }
    }

    fn timer_loop(&self) {
        let mut rt = self.lock();
        loop {
            let wait = match rt.engine.next_deadline() {
                Some(t) => t.saturating_duration_since(Instant::now()),
                None => Duration::from_secs(3600),
            };
            if !wait.is_zero() {
                rt = self
                    .wake
                    .wait_timeout(rt, wait)
                    .unwrap_or_else(|p| p.into_inner())
                    .0;
            }
            let due = rt.engine.tick(Instant::now());
            if due.is_empty() {
                continue;
            }
            let due: Vec<(String, PressedAs, Effect)> = due
                .into_iter()
                .map(|(key, effect)| {
                    let pressed = rt
                        .pressed_as
                        .remove(&key)
                        .unwrap_or_else(|| rt.pressed_now(&key));
                    (key, pressed, effect)
                })
                .collect();
            let held = rt.engine.held_modifiers();
            let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            drop(rt);
            modtap::set_held(&held);
            for (key, pressed, effect) in due {
                self.send(&key, &pressed, vec![effect], &held, Some(Fired::LongPress));
            }
            drop(_send_guard);
            rt = self.lock();
        }
    }

    pub fn set_binding(
        &self,
        profile: Option<String>,
        key: String,
        binding: Option<Binding>,
    ) -> Result<Config, String> {
        self.set_bindings(profile, HashMap::from([(key, binding)]))
    }

    pub fn set_bindings(
        &self,
        profile: Option<String>,
        updates: HashMap<String, Option<Binding>>,
    ) -> Result<Config, String> {
        let mut rt = self.lock();
        let next = rt.with_bindings(profile, updates)?;
        rt.commit(next)?;
        let released = rt.release_all_keys();
        let held = rt.engine.held_modifiers();
        let out = rt.config.clone();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&held);
        let _ = sender::post(&released, &held);
        Ok(out)
    }

    pub fn set_profiles(&self, profiles: Vec<Profile>) -> Result<Config, String> {
        let mut rt = self.lock();
        let mut next = rt.config.clone();
        next.profiles = profiles;
        next.tidy_sets();
        next.validate()?;
        rt.commit(next)?;
        if rt.config.profile(&rt.profile).is_none() {
            rt.profile = COMMON_PROFILE.into();
        }
        let released = rt.release_all_keys();
        let out = rt.config.clone();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&[]);
        let _ = sender::post(&released, &[]);
        // It asks for the lock of `rt`, which a press holds while it waits for this one.
        drop(_send_guard);
        crate::lcd::profiles_changed();
        Ok(out)
    }

    pub fn set_devices(&self, devices: Vec<Instance>) -> Result<Config, String> {
        let mut rt = self.lock();
        let mut next = rt.config.clone();
        next.devices = devices;
        next.forget_declined_devices();
        next.validate()?;
        rt.commit(next)?;
        let released = rt.release_all_keys();
        let out = rt.config.clone();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&[]);
        let _ = sender::post(&released, &[]);
        Ok(out)
    }

    pub fn decline_device(
        &self,
        unit: Option<String>,
        layout: Option<String>,
    ) -> Result<Config, String> {
        let mut rt = self.lock();
        rt.decline(unit, layout)?;
        Ok(rt.config.clone())
    }

    pub fn replace_config(&self, next: Config) -> Result<Config, String> {
        let mut rt = self.lock();
        let released = rt.replace_config(next)?;
        let out = rt.config.clone();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&[]);
        let _ = sender::post(&released, &[]);
        // It asks for the lock of `rt`, which a press holds while it waits for this one.
        drop(_send_guard);
        crate::lcd::profiles_changed();
        Ok(out)
    }

    /// The settings file could not be read: the defaults stand for it, and nothing was saved since.
    pub fn load_failed(&self) -> bool {
        self.lock().load_failed()
    }

    #[cfg(target_os = "macos")]
    pub fn set_show_in_dock(&self, on: bool) -> Result<Config, String> {
        let mut rt = self.lock();
        let mut next = rt.config.clone();
        next.show_in_dock = on;
        rt.commit(next)?;
        Ok(rt.config.clone())
    }

    /// Marks the first-close notice as shown. Returns true only the first time (the caller shows it then).
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn take_close_hint(&self) -> Result<bool, String> {
        self.lock().take_close_hint()
    }

    /// Remembers whether the main window is closed, so the next launch keeps that state.
    pub fn set_window_hidden(&self, hidden: bool) -> Result<(), String> {
        self.lock().set_window_hidden(hidden)
    }

    pub fn set_wip_account_name(&self, name: String) -> Result<Config, String> {
        let mut rt = self.lock();
        let mut next = rt.config.clone();
        next.wip_account_name = config::clean_account_name(&name);
        rt.commit(next)?;
        Ok(rt.config.clone())
    }

    pub fn name_wip_account(&self, name: &str) -> Result<String, String> {
        self.lock().name_wip_account(name)
    }

    /// Chosen in the settings of the MASTER knob. Nothing changes until it is turned.
    pub fn set_master_switch(&self, what: MasterSwitch) -> Result<Config, String> {
        let mut rt = self.lock();
        let mut next = rt.config.clone();
        next.master_switch = Some(what);
        rt.commit(next)?;
        master::drop_all();
        Ok(rt.config.clone())
    }

    pub fn set_long_press_ms(&self, ms: u32) -> Result<Config, String> {
        let mut rt = self.lock();
        let mut next = rt.config.clone();
        next.long_press_ms = ms;
        next.validate()?;
        rt.commit(next)?;
        Ok(rt.config.clone())
    }

    /// Lets go of everything, drops what has not run yet, and runs nothing for presses after it.
    pub fn stop_input(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.executor.stop();
        self.release_all_keys();
    }

    pub fn resume_input(&self) {
        self.executor.resume();
        self.stopped.store(false, Ordering::SeqCst);
    }

    /// A window of Patty came to the front: keys that a button holds go up, and a press that could still
    /// become a long one runs nothing.
    pub fn patty_came_to_front(&self) {
        let mut rt = self.lock();
        let released = rt.let_go();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&[]);
        if !released.is_empty()
            && let Err(e) = sender::post(&released, &[])
        {
            eprintln!("Patty: could not release the keys: {e}");
        }
    }

    /// Releases any keys currently held down by hold actions (called before the app exits).
    pub fn release_all_keys(&self) {
        let mut rt = self.lock();
        let released = rt.release_all_keys();
        let _send_guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        drop(rt);
        modtap::set_held(&[]);
        if !released.is_empty() {
            let _ = sender::post(&released, &[]);
        }
    }
}

impl Runtime {
    pub fn replace_config(&mut self, mut next: Config) -> Result<Vec<KeyEvent>, String> {
        next.tidy_sets();
        next.validate()?;
        self.commit(next)?;
        Ok(self.release_all_keys())
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn take_close_hint(&mut self) -> Result<bool, String> {
        if self.load_failed || self.config.close_hint_shown {
            return Ok(false);
        }
        let mut next = self.config.clone();
        next.close_hint_shown = true;
        self.commit(next)?;
        Ok(true)
    }

    pub fn set_window_hidden(&mut self, hidden: bool) -> Result<(), String> {
        if self.load_failed || self.config.window_hidden == hidden {
            return Ok(());
        }
        let mut next = self.config.clone();
        next.window_hidden = hidden;
        self.commit(next)
    }

    /// Ends what the buttons hold or wait for. They still count as down, so their release runs nothing.
    fn let_go(&mut self) -> Vec<KeyEvent> {
        self.pressed_as.clear();
        self.engine.release_all()
    }

    pub fn release_all_keys(&mut self) -> Vec<KeyEvent> {
        self.pressed_as.clear();
        self.down.clear();
        self.ports.clear();
        self.held_notes.clear();
        self.engine.release_all()
    }

    /// The buttons last pressed on one of these ports.
    fn keys_on_ports(&self, gone: &[String]) -> Vec<String> {
        self.ports
            .iter()
            .filter(|(_, port)| gone.contains(port))
            .map(|(key, _)| key.clone())
            .collect()
    }

    fn release_ports(&mut self, gone: &[String]) -> Vec<KeyEvent> {
        self.held_notes.retain(|_, (port, _)| !gone.contains(port));
        let keys = self.keys_on_ports(gone);
        let mut released = Vec::new();
        for key in keys {
            self.ports.remove(&key);
            if self.mark_up(&key, Source::Device) {
                self.pressed_as.remove(&key);
                released.extend(self.engine.cancel(&key));
            }
        }
        released
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Action;
    use crate::keymap::Modifier;
    use std::fs;

    #[test]
    fn the_first_signal_ties_a_waiting_device_to_its_unit_and_it_is_saved() {
        const PORT: &str = "SINCO SMC-PAD Pocket-Master";
        let dir = std::env::temp_dir().join(format!("patty-bind-unit-{}", std::process::id()));
        let path = dir.join("config.json");
        let (mut rt, _) = Runtime::load(path.clone());
        assert_eq!(
            rt.index.find(PORT, Some("AAA"), 10, 36),
            Found::Bind("smc-1".into(), rt.index.find(PORT, None, 10, 36).hit())
        );
        rt.bind_unit("smc-1", "AAA").unwrap();
        assert!(matches!(
            rt.index.find(PORT, Some("AAA"), 10, 36),
            Found::Hit(_)
        ));
        // Another unit is not this device, and none is left waiting for it.
        assert_eq!(rt.index.find(PORT, Some("BBB"), 10, 36), Found::None);
        assert_eq!(
            config::load(&path).unwrap().devices[1].unit.as_deref(),
            Some("AAA")
        );
        assert!(rt.bind_unit("nobody", "BBB").is_err());

        // Declined ones are kept once each, the newest last, and saved.
        rt.decline(Some("BBB".into()), None).unwrap();
        rt.decline(Some("CCC".into()), Some("fm1".into())).unwrap();
        rt.decline(Some("BBB".into()), None).unwrap();
        let saved = config::load(&path).unwrap();
        assert_eq!(saved.declined_units, ["CCC", "BBB"]);
        assert_eq!(saved.declined_layouts, ["fm1"]);
        assert!(rt.decline(None, Some("unknown-device".into())).is_err());
        for n in 0..config::DECLINED_MAX + 3 {
            rt.decline(Some(format!("U{n}")), None).unwrap();
        }
        assert_eq!(rt.config.declined_units.len(), config::DECLINED_MAX);
        assert_eq!(rt.config.declined_units[0], "U3");
        // Once a declined unit or model has a device, the "no" is over.
        rt.decline(Some("ZZZ".into()), Some("fm1".into())).unwrap();
        let mut next = rt.config.clone();
        next.devices
            .push(config::Instance::new("smc-2", "smc-pad-pocket", "2"));
        next.devices.retain(|d| d.id != "fm1");
        next.forget_declined_devices();
        rt.commit(next).unwrap();
        assert_eq!(rt.config.declined_layouts, ["fm1"]);
        assert!(
            matches!(rt.index.find(PORT, Some("ZZZ"), 10, 36), Found::Bind(id, _) if id == "smc-2")
        );
        rt.bind_unit("smc-2", "ZZZ").unwrap();
        assert!(!rt.config.declined_units.contains(&"ZZZ".to_string()));
        assert!(rt.config.declined_units.contains(&"U4".to_string()));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn binding_batch_keeps_config_on_validation_or_save_failure() {
        let dir = std::env::temp_dir().join(format!("patty-binding-batch-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut initial = Config::default();
        let binding = Binding {
            label: Some("Before".into()),
            ..Default::default()
        };
        let source = "fm1/knob.KNOB1:cw";
        let dest = "fm1/knob.KNOB1:ccw";
        initial
            .profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert(source.into(), binding.clone());
        config::save(&path, &initial).unwrap();
        let (mut rt, _) = Runtime::load(path.clone());
        let updates = |b| HashMap::from([(source.into(), None), (dest.into(), Some(b))]);
        // A knob has no long press, so a long-press icon on it is refused.
        let invalid = Binding {
            long_icon: Some("star".into()),
            ..binding.clone()
        };
        assert!(rt.with_bindings(None, updates(invalid)).is_err());
        assert_eq!(rt.config, initial);
        assert_eq!(config::load(&path).unwrap(), initial);

        let next = rt.with_bindings(None, updates(binding.clone())).unwrap();
        let tmp = path.with_extension("json.tmp");
        fs::create_dir(&tmp).unwrap();
        assert!(rt.commit(next.clone()).is_err());
        assert_eq!(rt.config, initial);
        assert_eq!(config::load(&path).unwrap(), initial);

        fs::remove_dir(&tmp).unwrap();
        rt.commit(next).unwrap();
        let saved = config::load(&path).unwrap();
        assert_eq!(rt.config, saved);
        let bindings = &saved.profile(COMMON_PROFILE).unwrap().bindings;
        assert!(!bindings.contains_key(source));
        assert_eq!(bindings.get(dest), Some(&binding));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_name_from_the_wip_image_is_kept_only_while_none_is_set() {
        let dir = std::env::temp_dir().join(format!("patty-rt-name-{}", std::process::id()));
        let path = dir.join("config.json");
        let (mut rt, _) = Runtime::load(path.clone());
        assert_eq!(rt.name_wip_account(" \n").unwrap(), "");
        assert!(!path.exists());
        assert_eq!(rt.name_wip_account("@日本語\n").unwrap(), "@日本語");
        assert_eq!(rt.name_wip_account("@other").unwrap(), "@日本語");
        assert_eq!(config::load(&path).unwrap().wip_account_name, "@日本語");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn commit_invalid_config_leaves_runtime_and_disk_unchanged() {
        let dir = std::env::temp_dir().join(format!("patty-rt-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut initial = Config::default();
        initial
            .profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert(
                "fm1/btn.FX".into(),
                Binding {
                    label: Some("元の設定".into()),
                    press: Some(Action::Key {
                        key: "KeyZ".into(),
                        mods: vec![Modifier::Cmd],
                        hold: false,
                    }),
                    ..Default::default()
                },
            );
        config::save(&path, &initial).unwrap();

        let (mut rt, problem) = Runtime::load(path.clone());
        assert!(problem.is_none());

        let mut bad = initial.clone();
        bad.format = "not-patty".into();
        assert!(rt.replace_config(bad).is_err());
        assert_eq!(rt.config, initial);
        assert_eq!(config::load(&path).unwrap(), initial);

        let mut bad_ver = initial.clone();
        bad_ver.version = 2;
        assert!(rt.replace_config(bad_ver).is_err());
        assert_eq!(rt.config, initial);
        assert_eq!(config::load(&path).unwrap(), initial);

        let mut bad_key = initial.clone();
        bad_key
            .profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert(
                "fm1/btn.SEL".into(),
                Binding {
                    press: Some(Action::Key {
                        key: "UnknownKey".into(),
                        mods: vec![],
                        hold: false,
                    }),
                    ..Default::default()
                },
            );
        assert!(rt.replace_config(bad_key).is_err());
        assert_eq!(rt.config, initial);
        assert_eq!(config::load(&path).unwrap(), initial);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn control_down_in_two_places_is_released_with_the_last_one() {
        let path =
            std::env::temp_dir().join(format!("patty-rt-down-{}/config.json", std::process::id()));
        let (mut rt, _) = Runtime::load(path);
        for (first, last) in [
            (Source::Device, Source::Screen),
            (Source::Screen, Source::Device),
        ] {
            rt.mark_down("fm1/btn.FX", Source::Device);
            rt.mark_down("fm1/btn.FX", Source::Screen);
            assert!(!rt.mark_up("fm1/btn.FX", first));
            assert!(rt.mark_up("fm1/btn.FX", last));
        }
        assert!(rt.mark_down("fm1/btn.FX", Source::Device));
        assert!(!rt.mark_down("fm1/btn.FX", Source::Screen));
        // Again without the end of the first one: the device may have lost it.
        rt.release_all_keys();
        assert!(rt.mark_down("fm1/btn.FX", Source::Device));
        assert!(rt.mark_down("fm1/btn.FX", Source::Device));
        rt.release_all_keys();
        assert!(rt.mark_up("fm1/btn.FX", Source::Screen));
    }

    #[test]
    fn unplugging_lets_go_of_that_device_only() {
        let path =
            std::env::temp_dir().join(format!("patty-rt-ports-{}/config.json", std::process::id()));
        let (mut rt, _) = Runtime::load(path);
        let hold = |key: &str| -> Binding {
            serde_json::from_value(serde_json::json!({
                "press": { "type": "key", "key": key, "mods": [], "hold": true }
            }))
            .unwrap()
        };
        for (control, port, key) in [("a/1", "A", "F17"), ("b/1", "B", "F18")] {
            rt.ports.insert(control.into(), port.into());
            rt.mark_down(control, Source::Device);
            rt.engine
                .press(control, Some(&hold(key)), false, Instant::now(), 500);
        }
        assert!(rt.release_ports(&["C".into()]).is_empty());
        assert_eq!(rt.release_ports(&["B".into()]).len(), 1);
        assert!(rt.engine.is_active("a/1") && !rt.engine.is_active("b/1"));
        // Still pressed on the screen: that one lets go of it.
        rt.mark_down("a/1", Source::Screen);
        assert!(rt.release_ports(&["A".into()]).is_empty());
        assert!(rt.engine.is_active("a/1"));
    }

    #[test]
    fn press_on_screen_without_an_end_does_not_hold_the_device_back() {
        let path =
            std::env::temp_dir().join(format!("patty-rt-stale-{}/config.json", std::process::id()));
        let (mut rt, _) = Runtime::load(path);
        rt.mark_down("fm1/btn.FX", Source::Screen);
        rt.drop_stale_screen("fm1/btn.FX", || true);
        assert!(!rt.mark_down("fm1/btn.FX", Source::Device));
        rt.drop_stale_screen("fm1/btn.FX", || false);
        assert!(rt.mark_up("fm1/btn.FX", Source::Device));
        // The end that arrives late changes nothing.
        assert!(rt.mark_up("fm1/btn.FX", Source::Screen));
    }

    #[test]
    fn broken_config_does_not_replace_the_last_good_backup() {
        let dir = std::env::temp_dir().join(format!("patty-rt-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let dated = || -> Vec<PathBuf> {
            let mut v: Vec<PathBuf> = fs::read_dir(config::backup_dir(&path))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(".json"))
                })
                .collect();
            v.sort();
            v
        };
        config::save(&path, &Config::default()).unwrap();
        let (rt, _) = Runtime::load(path.clone());
        crate::ExportedConfig::capture(&dir, rt.config.clone(), None)
            .unwrap()
            .backup(&dir)
            .unwrap();
        let baks = dated();
        assert_eq!(baks.len(), 1);
        let good = fs::read(&baks[0]).unwrap();
        let saved =
            crate::parse_imported_config(std::str::from_utf8(&good).unwrap(), "backup").unwrap();
        assert_eq!(saved.config, rt.config);
        assert!(saved.preferences.is_none() && saved.icon_images.is_none());
        assert!(!path.with_extension("json.bak.tmp").exists());

        fs::write(&path, "{").unwrap();
        let (mut rt, problem) = Runtime::load(path.clone());
        assert!(problem.is_some());
        rt.replace_config(Config::default()).unwrap();
        assert_eq!(dated(), baks);
        assert_eq!(fs::read(&baks[0]).unwrap(), good);
        assert_eq!(
            fs::read(path.with_extension("json.broken.bak")).unwrap(),
            b"{"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_what_types_nothing_runs_over_patty() {
        let key = || Action::Key {
            key: "KeyQ".into(),
            mods: vec![Modifier::Cmd],
            hold: false,
        };
        let volume = || Action::Media {
            key: config::MediaKey::VolumeUp,
        };
        let open = Action::Open {
            target: "/Applications/Notes.app".into(),
            folder: false,
        };
        let steps = Action::Sequence {
            steps: vec![volume()],
        };
        for (press, long_press) in [(key(), None), (open, None), (steps, Some(key()))] {
            let b = Binding {
                press: Some(press),
                long_press,
                ..Default::default()
            };
            assert_eq!(over_patty(b), None);
        }
        for action in [volume(), Action::Memo, Action::Wip] {
            let b = Binding {
                press: Some(action.clone()),
                long_press: Some(key()),
                ..Default::default()
            };
            let left = over_patty(b).unwrap();
            assert_eq!((left.press, left.long_press), (Some(action), None));
        }
        let long = over_patty(Binding {
            press: Some(key()),
            long_press: Some(volume()),
            ..Default::default()
        });
        let long = long.unwrap();
        assert_eq!((long.press, long.long_press), (None, Some(volume())));
    }

    #[test]
    fn the_settings_run_the_profile_they_show() {
        let (mut rt, _) = Runtime::load(
            std::env::temp_dir()
                .join(format!("patty-open-profile-{}", std::process::id()))
                .join("config.json"),
        );
        for (id, app) in [("app:csp", "CLIP STUDIO PAINT"), ("app:notes", "Notes")] {
            rt.config.profiles.push(Profile {
                id: id.into(),
                name: app.into(),
                app: Some(app.into()),
                bindings: Default::default(),
                action_sets: Default::default(),
            });
        }
        assert_eq!(rt.profile_to_run(Some("Patty"), true), COMMON_PROFILE); // the page told none yet
        rt.open_profile = Some("app:csp".into());
        assert_eq!(rt.profile_to_run(Some("Patty"), true), "app:csp");
        assert_eq!(rt.profile_to_run(Some("Notes"), false), "app:notes");
        rt.open_profile = Some("app:gone".into());
        assert_eq!(rt.profile_to_run(Some("Patty"), true), COMMON_PROFILE);
    }

    #[test]
    fn patty_in_front_lets_go_of_held_and_waiting_buttons() {
        let key = |k: &str, hold| Action::Key {
            key: k.into(),
            mods: vec![],
            hold,
        };
        let (mut rt, _) = Runtime::load(
            std::env::temp_dir()
                .join(format!("patty-let-go-{}", std::process::id()))
                .join("config.json"),
        );
        let holds = Binding {
            press: Some(key("AltLeft", true)),
            ..Default::default()
        };
        let waits = Binding {
            press: Some(key("KeyA", false)),
            long_press: Some(key("KeyB", false)),
            ..Default::default()
        };
        let now = Instant::now();
        for (control, binding) in [("fm1/a", &holds), ("fm1/b", &waits)] {
            assert!(rt.mark_down(control, Source::Device));
            rt.engine.press(control, Some(binding), false, now, 300);
        }
        let ups = rt.let_go();
        assert_eq!(ups.len(), 1);
        assert!(!ups[0].down);
        assert!(rt.engine.held_modifiers().is_empty());
        assert_eq!(rt.engine.next_deadline(), None);
        for control in ["fm1/a", "fm1/b"] {
            assert!(rt.mark_up(control, Source::Device));
            assert_eq!(rt.engine.release(control), (vec![], None));
        }
    }

    #[test]
    fn release_all_keys_drains_held_keys() {
        let dir =
            std::env::temp_dir().join(format!("patty-rt-release-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let (mut rt, _) = Runtime::load(path);
        let hold_binding = Binding {
            press: Some(Action::Key {
                key: "AltLeft".into(),
                mods: vec![],
                hold: true,
            }),
            ..Default::default()
        };
        let _ = rt.engine.press(
            "fm1/btn.FX",
            Some(&hold_binding),
            false,
            Instant::now(),
            300,
        );
        assert_eq!(rt.engine.held_modifiers(), vec![Modifier::Alt]);

        let released = rt.release_all_keys();
        assert_eq!(released.len(), 1);
        assert!(!released[0].down);
        assert!(rt.engine.held_modifiers().is_empty());
        assert!(rt.release_all_keys().is_empty());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn switching_profile_while_key_is_held_keeps_original_action_until_release() {
        let dir = std::env::temp_dir().join(format!("patty-rt-hold-switch-{}", std::process::id()));
        let (mut rt, _) = Runtime::load(dir.join("config.json"));

        // Common profile: btn.FX holds AltLeft, btn.SEL has a long press (tap KeyA, long KeyB).
        rt.config
            .profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert(
                "fm1/btn.FX".into(),
                Binding {
                    press: Some(Action::Key {
                        key: "AltLeft".into(),
                        mods: vec![],
                        hold: true,
                    }),
                    ..Default::default()
                },
            );
        rt.config
            .profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert(
                "fm1/btn.SEL".into(),
                Binding {
                    press: Some(Action::Key {
                        key: "KeyA".into(),
                        mods: vec![],
                        hold: false,
                    }),
                    long_press: Some(Action::Key {
                        key: "KeyB".into(),
                        mods: vec![],
                        hold: false,
                    }),
                    ..Default::default()
                },
            );

        // App profile ("CLIP STUDIO PAINT"): overrides btn.FX to hold ShiftLeft, btn.SEL to KeyZ, and btn.HOME to KeyP.
        let mut app_bindings = std::collections::BTreeMap::new();
        app_bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                press: Some(Action::Key {
                    key: "ShiftLeft".into(),
                    mods: vec![],
                    hold: true,
                }),
                ..Default::default()
            },
        );
        app_bindings.insert(
            "fm1/btn.SEL".into(),
            Binding {
                press: Some(Action::Key {
                    key: "KeyZ".into(),
                    mods: vec![],
                    hold: false,
                }),
                ..Default::default()
            },
        );
        app_bindings.insert(
            "fm1/btn.HOME".into(),
            Binding {
                press: Some(Action::Key {
                    key: "KeyP".into(),
                    mods: vec![],
                    hold: false,
                }),
                ..Default::default()
            },
        );
        rt.config.profiles.push(Profile {
            id: "app:csp".into(),
            name: "CLIP STUDIO PAINT".into(),
            app: Some("CLIP STUDIO PAINT".into()),
            bindings: app_bindings,
            action_sets: Default::default(),
        });

        let t0 = Instant::now();
        // 1. Press btn.FX (hold AltLeft) and btn.SEL (pending long press) while in the common profile.
        rt.profile = rt.resolve_profile_for_app(Some("Finder"));
        assert_eq!(rt.profile, COMMON_PROFILE);
        let (b_fx, fx_from_common) = rt.binding_with_source("fm1/btn.FX").unwrap();
        let (_, fired_fx) = rt.engine.press("fm1/btn.FX", Some(&b_fx), false, t0, 300);
        rt.pressed_as.insert(
            "fm1/btn.FX".into(),
            PressedAs {
                from_common: fx_from_common,
                ..rt.pressed_now("fm1/btn.FX")
            },
        );
        assert_eq!(fired_fx, Some(Fired::HoldStart));
        assert_eq!(rt.engine.held_modifiers(), vec![Modifier::Alt]);

        let (b_sel, sel_from_common) = rt.binding_with_source("fm1/btn.SEL").unwrap();
        let (eff_sel, fired_sel) = rt.engine.press("fm1/btn.SEL", Some(&b_sel), false, t0, 300);
        rt.pressed_as.insert(
            "fm1/btn.SEL".into(),
            PressedAs {
                from_common: sel_from_common,
                ..rt.pressed_now("fm1/btn.SEL")
            },
        );
        assert!(eff_sel.is_empty() && fired_sel.is_none());

        // 2. While both keys are still held down, the user switches to CLIP STUDIO PAINT and presses btn.HOME.
        rt.profile = rt.resolve_profile_for_app(Some("CLIP STUDIO PAINT"));
        assert_eq!(rt.profile, "app:csp");
        let (b_home, home_from_common) = rt.binding_with_source("fm1/btn.HOME").unwrap();
        assert!(!home_from_common);
        let (eff_home, fired_home) = rt.engine.press(
            "fm1/btn.HOME",
            Some(&b_home),
            false,
            t0 + Duration::from_millis(50),
            300,
        );
        assert_eq!(fired_home, Some(Fired::Press));
        assert_eq!(eff_home.len(), 1);

        // 3. Releasing btn.FX and btn.SEL in the new app still releases AltLeft and fires KeyA from the original profile.
        let orig_fx = rt.pressed_as.remove("fm1/btn.FX").unwrap();
        assert_eq!(orig_fx.profile, COMMON_PROFILE);
        assert!(orig_fx.from_common);
        let (rel_fx, fired_rel_fx) = rt.engine.release("fm1/btn.FX");
        assert_eq!(fired_rel_fx, Some(Fired::HoldEnd));
        assert_eq!(
            rel_fx,
            vec![Effect::Keys(vec![KeyEvent {
                code: crate::keymap::mac_code("AltLeft").unwrap(),
                down: false,
                mods: vec![],
                modifier_key: true,
            }])]
        );
        assert!(rt.engine.held_modifiers().is_empty());

        let orig_sel = rt.pressed_as.remove("fm1/btn.SEL").unwrap();
        assert_eq!(orig_sel.profile, COMMON_PROFILE);
        assert!(orig_sel.from_common);
        let (rel_sel, fired_rel_sel) = rt.engine.release("fm1/btn.SEL");
        assert_eq!(fired_rel_sel, Some(Fired::Press));
        let key_a = crate::keymap::mac_code("KeyA").unwrap();
        assert_eq!(
            rel_sel,
            vec![Effect::Keys(vec![
                KeyEvent {
                    code: key_a,
                    down: true,
                    mods: vec![],
                    modifier_key: false
                },
                KeyEvent {
                    code: key_a,
                    down: false,
                    mods: vec![],
                    modifier_key: false
                },
            ])]
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn one_preset_is_used_and_a_press_stays_in_the_one_it_began_in() {
        use crate::config::Preset;
        let dir = std::env::temp_dir().join(format!("patty-preset-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (mut rt, _) = Runtime::load(dir.join("config.json"));
        let named = |label: &str| Binding {
            label: Some(label.into()),
            ..Default::default()
        };
        let label =
            |rt: &Runtime, key: &str| rt.binding_with_source(key).and_then(|(b, _)| b.label);
        let common = rt.config.profile_mut(COMMON_PROFILE).unwrap();
        for (key, name) in [
            ("fm1/btn.FX", "top"),
            ("@left:fm1/btn.FX", "left"),
            ("smc-1/pad.1", "one"),
            ("@top:smc-1/pad.1", "two"),
        ] {
            common.bindings.insert(key.into(), named(name));
        }
        common.find_presets();
        // What was picked in 1.2.0 is not used.
        let picked = [("smc-1".to_string(), Preset::Top)].into();
        rt.config.sets_in_use.insert(COMMON_PROFILE.into(), picked);
        assert_eq!(label(&rt, "fm1/btn.FX").as_deref(), Some("top"));
        assert_eq!(label(&rt, "smc-1/pad.1").as_deref(), Some("one"));
        // What it leaves empty stays empty.
        assert_eq!(label(&rt, "fm1/btn.SEL"), None);
        let drawn = |rt: &Runtime, as_| rt.runs_as_drawn(COMMON_PROFILE, "smc-1", as_);
        assert!(drawn(&rt, Some("smc-1")) && drawn(&rt, None));
        // A picture that 1.2.0 made of the other one.
        assert!(!drawn(&rt, Some("@top:smc-1")));

        // The first one was turned off: the nearest that is on. What is held is let go of as it began.
        let pressed = rt.pressed_now("smc-1/pad.1");
        rt.pressed_as.insert("smc-1/pad.1".into(), pressed);
        let sets = rt.config.profiles[0].action_sets.get_mut("smc-1").unwrap();
        sets.off.insert(Preset::Left);
        assert_eq!(label(&rt, "smc-1/pad.1").as_deref(), Some("two"));
        assert_eq!(rt.pressed_as["smc-1/pad.1"].key, "smc-1/pad.1");
        assert!(drawn(&rt, Some("@top:smc-1")));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn take_close_hint_does_not_overwrite_corrupt_config_file() {
        let dir =
            std::env::temp_dir().join(format!("patty-corrupt-hint-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let broken = "{ not valid json";
        fs::write(&path, broken).unwrap();

        let (mut rt, problem) = Runtime::load(path.clone());
        assert!(problem.is_some());
        assert!(rt.load_failed);
        // Closing the window while in broken-config fallback must not overwrite the user's file.
        assert_eq!(rt.take_close_hint(), Ok(false));
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        // Nor does a press on a device that waits for its unit.
        let device = rt.config.devices[0].id.clone();
        assert!(rt.bind_unit(&device, "unit").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        // Nor does saying no to a new device; it is remembered until something is saved.
        rt.decline(Some("BBB".into()), None).unwrap();
        assert_eq!(rt.config.declined_units, ["BBB"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);

        // First explicit save backs up the broken file to `config.json.broken.bak` before overwriting.
        rt.commit(Config::default()).unwrap();
        assert!(!rt.load_failed);
        assert_eq!(
            fs::read_to_string(path.with_extension("json.broken.bak")).unwrap(),
            broken
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn replace_config_failure_keeps_held_keys_intact() {
        let dir = std::env::temp_dir().join(format!("patty-hold-err-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let (mut rt, problem) = Runtime::load(path.clone());
        assert!(problem.is_none());

        let hold_binding = Binding {
            press: Some(Action::Key {
                key: "AltLeft".into(),
                mods: vec![],
                hold: true,
            }),
            ..Default::default()
        };
        let t0 = Instant::now();
        rt.engine
            .press("fm1/btn.FX", Some(&hold_binding), false, t0, 300);
        assert_eq!(rt.engine.held_modifiers(), vec![Modifier::Alt]);

        // An invalid config fails validation before releasing held keys.
        let bad = Config {
            version: 999,
            ..Default::default()
        };
        assert!(rt.replace_config(bad).is_err());
        assert_eq!(rt.engine.held_modifiers(), vec![Modifier::Alt]);

        // A valid config succeeds and returns the key-up events.
        let released = rt.replace_config(Config::default()).unwrap();
        assert!(!released.is_empty());
        assert!(rt.engine.held_modifiers().is_empty());

        fs::remove_dir_all(&dir).ok();
    }
}
