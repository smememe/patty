//! Runs the actions other than hotkeys (menu item, mouse click, text, sequence with waits) on
//! one worker thread, in order, so a sequence's waits never hold up the MIDI input.

use crate::i18n::t;
use crate::tf;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Action;
use crate::engine;
use crate::menus;
use crate::sender;

pub const COMMON_MENU_ERROR: &str =
    "メニューは、アプリケーション別のプロファイルで設定してください";
pub const WINDOWS_MENU_ERROR: &str =
    "Windowsではメニューのアクションは使用できません。ショートカットのアクションを使用してください";
pub const APP_SWITCHED_ERROR: &str =
    "アクション実行中にアプリケーションが切り替わったため、中止しました";

/// A step that sends something to the app in front (a wait sends nothing).
fn step_sends_input(step: &Action) -> bool {
    !matches!(step, Action::Wait { .. })
}

/// Asks whether a window of Patty is in front now (`float::patty_in_front`).
#[derive(Clone)]
pub struct PattyInFront(Arc<dyn Fn() -> bool + Send + Sync>);

impl PattyInFront {
    pub fn new(ask: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(ask))
    }
}

impl std::fmt::Debug for PattyInFront {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PattyInFront")
    }
}

#[derive(Clone, Debug)]
pub struct RunContext {
    pub is_common: bool,
    pub is_windows: bool,
    /// Set for "試す" in an app-specific profile so the target app is activated before pressing a menu.
    pub try_app: Option<String>,
    /// Inside a sequence: the app it started in, the only one its menu steps may touch.
    pub started_in: Option<String>,
    /// Set when the app is about to end or be replaced: what has not run yet is dropped.
    pub canceled: Arc<AtomicBool>,
    /// This run only: set when its button is pressed again or its device is unplugged (B-06).
    pub abort: Arc<AtomicBool>,
    /// A-05: asked right before each input, which must not go to Patty: it may have come to the front after the
    /// press. None for "試す", which looks for itself (`try_check`).
    pub patty_in_front: Option<PattyInFront>,
}

impl RunContext {
    pub fn for_current_os(is_common: bool, try_app: Option<String>) -> Self {
        Self {
            is_common,
            is_windows: cfg!(target_os = "windows"),
            try_app,
            started_in: None,
            canceled: Arc::default(),
            abort: Arc::default(),
            patty_in_front: None,
        }
    }

    fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::SeqCst) || self.abort.load(Ordering::SeqCst)
    }

    /// Whether this action would go to a window of Patty now.
    fn would_reach_patty(&self, action: &Action) -> bool {
        step_sends_input(action)
            && !action.runs_over_patty()
            && self.patty_in_front.as_ref().is_some_and(|p| (p.0)())
    }

    /// Returns early when canceled.
    fn wait(&self, time: Duration) {
        let end = Instant::now() + time;
        while !self.is_canceled() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            thread::sleep(left.min(CANCEL_POLL));
        }
    }
}

/// Called with (binding key, error message) when an action fails.
pub type OnError = Box<dyn Fn(&str, &str) + Send + Sync>;
type SharedOnError = Arc<dyn Fn(&str, &str) + Send + Sync>;

const MAX_CONCURRENT_SEQUENCES: usize = 8;

/// One macro or music action running on its own thread.
struct Running {
    /// Tells this run apart from a later one under the same dedup key.
    id: u64,
    /// The binding key of the button that started it (without `#long`).
    button: String,
    /// Only macros stop when their button is pressed again; music is just not started twice.
    is_macro: bool,
    abort: Arc<AtomicBool>,
}

/// Running actions by dedup key (the binding key, or `key#long` for a long press).
type ActiveRuns = HashMap<String, Running>;

/// Takes the macros started by one of `buttons` out of `active` and tells them to stop.
/// Returns how many there were.
fn abort_macros_of(active: &mut ActiveRuns, buttons: &[&str]) -> usize {
    let keys: Vec<String> = active
        .iter()
        .filter(|(_, r)| r.is_macro && buttons.contains(&r.button.as_str()))
        .map(|(k, _)| k.clone())
        .collect();
    for k in &keys {
        if let Some(r) = active.remove(k) {
            r.abort.store(true, Ordering::SeqCst);
        }
    }
    keys.len()
}

struct SequenceGuard {
    key: String,
    id: u64,
    active: Arc<Mutex<ActiveRuns>>,
}

impl Drop for SequenceGuard {
    fn drop(&mut self) {
        let mut active = self.active.lock().unwrap_or_else(|p| p.into_inner());
        // A stopped macro is out already, and a new one may run under the same key.
        if active.get(&self.key).is_some_and(|r| r.id == self.id) {
            active.remove(&self.key);
        }
    }
}

pub struct Executor {
    tx: Sender<(String, Action, RunContext)>,
    on_error: SharedOnError,
    active_sequences: Arc<Mutex<ActiveRuns>>,
    next_run_id: AtomicU64,
    /// Shared by everything submitted since the last `resume`; None while stopped.
    canceled: Mutex<Option<Arc<AtomicBool>>>,
}

impl Executor {
    pub fn start(on_error: OnError) -> Executor {
        let (tx, rx) = mpsc::channel::<(String, Action, RunContext)>();
        let on_error: SharedOnError = Arc::from(on_error);
        let worker_err = on_error.clone();
        thread::Builder::new()
            .name("patty-actions".into())
            .spawn(move || {
                for (key, action, ctx) in rx {
                    // Clicks of a knob can still wait here when Patty comes to the front. Dropped without a
                    // word, as a press over Patty is.
                    if ctx.would_reach_patty(&action) {
                        continue;
                    }
                    if let Err(e) = run_with_context(&action, &ctx) {
                        eprintln!("Patty: {key}: {e}");
                        worker_err(&key, &e);
                    }
                }
            })
            .expect("failed to start the action thread");
        Executor {
            tx,
            on_error,
            active_sequences: Arc::new(Mutex::new(HashMap::new())),
            next_run_id: AtomicU64::new(0),
            canceled: Mutex::new(Some(Arc::default())),
        }
    }

    /// B-06: stops the macros this button started (tap or long press). True when one was running;
    /// the press that stopped it then runs nothing.
    pub fn abort_macros_of(&self, button: &str) -> bool {
        self.abort_macros_of_buttons(&[button]) > 0
    }

    /// Stops the macros started by a button of one of these devices, wherever it was pressed
    /// (the device itself or the cheat sheet). Returns how many there were.
    pub fn abort_macros_of_devices(&self, devices: &[String]) -> usize {
        let mut active = self
            .active_sequences
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let buttons: Vec<String> = active
            .values()
            .filter(|r| {
                let device = crate::config::device_of(crate::config::split_preset(&r.button).0);
                devices.iter().any(|d| d == device)
            })
            .map(|r| r.button.clone())
            .collect();
        let buttons: Vec<&str> = buttons.iter().map(String::as_str).collect();
        abort_macros_of(&mut active, &buttons)
    }

    /// Stops the macros started by any of these buttons. Returns how many there were.
    pub fn abort_macros_of_buttons(&self, buttons: &[&str]) -> usize {
        let mut active = self
            .active_sequences
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        abort_macros_of(&mut active, buttons)
    }

    /// Drops what was submitted and has not run yet, including the rest of a running sequence,
    /// and whatever is submitted until `resume`: a press may be on its way here already.
    pub fn stop(&self) {
        let mut canceled = self.canceled.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(c) = canceled.take() {
            c.store(true, Ordering::SeqCst);
        }
    }

    pub fn resume(&self) {
        let mut canceled = self.canceled.lock().unwrap_or_else(|p| p.into_inner());
        canceled.get_or_insert_default();
    }

    #[cfg(test)]
    pub fn submit(&self, binding_key: &str, action: Action, ctx: RunContext) {
        self.submit_for(binding_key, binding_key, action, ctx);
    }

    pub fn submit_for(
        &self,
        binding_key: &str,
        dedup_key: &str,
        action: Action,
        mut ctx: RunContext,
    ) {
        let canceled = self.canceled.lock().unwrap_or_else(|p| p.into_inner());
        let Some(canceled) = canceled.clone() else {
            return;
        };
        ctx.canceled = canceled;
        ctx.abort = Arc::default(); // one per run, even for a context that was cloned
        // Run sequences and music on their own short-lived thread so long `Wait` steps, or a music
        // app that is still launching, never stall other buttons. Ignore duplicate triggers of the
        // same one while it is still running.
        if matches!(
            action,
            Action::Sequence { .. }
                | Action::Music { .. }
                | Action::Media {
                    key: crate::config::MediaKey::Shuffle | crate::config::MediaKey::Repeat
                }
        ) {
            let mut active = self
                .active_sequences
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if active.contains_key(dedup_key) || active.len() >= MAX_CONCURRENT_SEQUENCES {
                return;
            }
            let id = self.next_run_id.fetch_add(1, Ordering::Relaxed);
            active.insert(
                dedup_key.to_string(),
                Running {
                    id,
                    button: binding_key.to_string(),
                    is_macro: matches!(action, Action::Sequence { .. }),
                    abort: ctx.abort.clone(),
                },
            );
            drop(active);

            let key = binding_key.to_string();
            let guard_key = dedup_key.to_string();
            let on_error = self.on_error.clone();
            let active_set = self.active_sequences.clone();
            let spawned = thread::Builder::new()
                .name("patty-sequence".into())
                .spawn(move || {
                    let _guard = SequenceGuard {
                        key: guard_key,
                        id,
                        active: active_set,
                    };
                    if let Err(e) = run_with_context(&action, &ctx) {
                        eprintln!("Patty: {key}: {e}");
                        on_error(&key, &e);
                    }
                });
            if let Err(e) = spawned {
                let mut active = self
                    .active_sequences
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if active.get(dedup_key).is_some_and(|r| r.id == id) {
                    active.remove(dedup_key);
                }
                eprintln!("Patty: {binding_key}: failed to spawn sequence thread: {e}");
            }
            return;
        }
        // The worker lives as long as the app; a send can only fail while quitting.
        let _ = self.tx.send((binding_key.to_string(), action, ctx));
    }
}

/// Short pause between the steps of a sequence, so apps can keep up.
const STEP_GAP: Duration = Duration::from_millis(30);
/// How soon a wait notices that it was canceled.
const CANCEL_POLL: Duration = Duration::from_millis(50);
const ACTIVATE_POLL: Duration = Duration::from_millis(50);
const ACTIVATE_TIMEOUT: Duration = Duration::from_secs(2);
const ACTIVATE_SETTLE: Duration = Duration::from_millis(100);

fn activate_and_press_menu(app_name: &str, path: &[String]) -> Result<(), String> {
    let target = app_name.trim();
    if !menus::is_app_running(target) {
        return Err(tf!("実行できませんでした。{target}を起動してください"; target = target));
    }
    if !menus::is_frontmost_app(target) {
        menus::activate_app(target)?;
        let deadline = Instant::now() + ACTIVATE_TIMEOUT;
        while !menus::is_frontmost_app(target) {
            if Instant::now() >= deadline {
                return Err(tf!("{target}を前面に表示できませんでした"; target = target));
            }
            thread::sleep(ACTIVATE_POLL);
        }
        thread::sleep(ACTIVATE_SETTLE);
    }
    sender::press_menu(path)
}

pub fn run_with_context(action: &Action, ctx: &RunContext) -> Result<(), String> {
    if ctx.is_canceled() {
        return Ok(());
    }
    match action {
        Action::Key { .. } => {
            let _guard = sender::SEND_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            // The macro may have been stopped while this waited for another send to end.
            if ctx.is_canceled() {
                return Ok(());
            }
            // Windows has one key state for everything: without this, the shortcut would let go of a
            // modifier that a button still holds.
            let held = if cfg!(target_os = "windows") {
                crate::modtap::held()
            } else {
                vec![]
            };
            sender::post(&engine::tap(action), &held)
        }
        Action::Menu { path } => {
            if ctx.is_windows {
                return Err(t(WINDOWS_MENU_ERROR).into());
            }
            if ctx.is_common {
                return Err(t(COMMON_MENU_ERROR).into());
            }
            if let Some(app) = &ctx.try_app {
                activate_and_press_menu(app, path)
            } else {
                if let Some(app) = &ctx.started_in
                    && !menus::is_frontmost_app(app)
                {
                    return Err(
                        t("アクション実行中にアプリケーションが切り替わったため、メニューを実行できませんでした").into(),
                    );
                }
                sender::press_menu(path)
            }
        }
        Action::Mouse {
            at,
            x,
            y,
            display,
            button,
            clicks,
        } => match at {
            crate::config::MouseAt::Point => {
                let (Some(x), Some(y)) = (*x, *y) else {
                    return Err(t("クリックする位置が正しくありません").into());
                };
                let point =
                    crate::displays::global_point(x, y, display.as_ref(), &crate::displays::all())?;
                sender::click(Some(point), *button, *clicks)
            }
            crate::config::MouseAt::Cursor => sender::click(None, *button, *clicks),
        },
        Action::Text { text } => {
            let expanded = expand_text_template(text, local_now());
            sender::type_text(&expanded)
        }
        Action::Open { target, .. } => sender::open_target(target),
        Action::Url { url } => {
            crate::config::validate_action_url(url)?;
            sender::open_url(url)
        }
        Action::Memo => crate::memo::toggle(),
        Action::Wip => crate::open_wip(),
        Action::Media {
            key: crate::config::MediaKey::Shuffle,
        } => crate::music::shuffle(),
        Action::Media {
            key: crate::config::MediaKey::Repeat,
        } => crate::music::repeat(),
        Action::Media { key } => sender::media_key(*key),
        Action::Sound { id } => crate::sound::play(id),
        Action::Music {
            service,
            kind,
            id,
            name,
            artist,
        } => crate::music::toggle(*service, *kind, id, name, artist),
        Action::Wait { ms } => {
            ctx.wait(Duration::from_millis(*ms as u64));
            Ok(())
        }
        Action::Sequence { steps } => {
            let mut ctx = ctx.clone();
            // B-06: a macro of an app-specific profile stops when another app comes to the front;
            // one of the common profile goes on.
            ctx.started_in = if ctx.is_common {
                None
            } else {
                menus::app_in_use_now()
            };
            for (i, step) in steps.iter().enumerate() {
                if ctx.is_canceled() {
                    return Ok(()); // stopped between steps: each step lets go of its own keys
                }
                if i > 0
                    && step_sends_input(step)
                    && let Some(app) = &ctx.started_in
                    && !menus::is_frontmost_app(app)
                {
                    return Err(format!("STEP {}: {}", i + 1, t(APP_SWITCHED_ERROR)));
                }
                // Also in the common profile, which goes on in any other app.
                if ctx.would_reach_patty(step) {
                    return Err(format!("STEP {}: {}", i + 1, t(APP_SWITCHED_ERROR)));
                }
                run_with_context(step, &ctx).map_err(|e| format!("STEP {}: {e}", i + 1))?;
                if matches!(
                    step,
                    Action::Open { .. } | Action::Url { .. } | Action::Mouse { .. }
                ) {
                    ctx.started_in = None; // the sequence itself moved to another app
                }
                if !matches!(step, Action::Wait { .. }) {
                    thread::sleep(STEP_GAP);
                }
            }
            Ok(())
        }
    }
}

/// A window's frame, in the units the mouse action uses: global points on macOS,
/// virtual-screen pixels on Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    /// From a window's outer position and size in physical pixels. `scale` is the window's scale
    /// factor where the mouse uses points (macOS), 1 where it uses pixels (Windows).
    pub fn from_physical(x: i32, y: i32, width: u32, height: u32, scale: f64) -> Frame {
        let s = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        Frame {
            x: f64::from(x) / s,
            y: f64::from(y) / s,
            width: f64::from(width) / s,
            height: f64::from(height) / s,
        }
    }

    pub fn contains(&self, (px, py): (f64, f64)) -> bool {
        px >= self.x && px < self.x + self.width && py >= self.y && py < self.y + self.height
    }
}

/// Where a mouse action clicks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClickAt {
    /// From the top-left corner of the display, when there is one.
    Point(f64, f64, Option<crate::config::MouseDisplay>),
    Cursor,
}

/// B-07: what "試す" looks at when its countdown ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TryCheck {
    /// Runs as it is.
    Nothing,
    /// A mouse action, or a macro whose first step is one: not inside Patty's main window.
    Click(ClickAt),
    /// Any other macro of an app-specific profile: that app must be in front.
    ProfileApp,
    /// Any other macro of the common profile: Patty must not be in front.
    NotPatty,
}

fn click_at(action: &Action) -> Option<ClickAt> {
    match action {
        Action::Mouse {
            at: crate::config::MouseAt::Point,
            x: Some(x),
            y: Some(y),
            display,
            ..
        } => Some(ClickAt::Point(*x, *y, *display)),
        Action::Mouse {
            at: crate::config::MouseAt::Cursor,
            ..
        } => Some(ClickAt::Cursor),
        _ => None,
    }
}

pub fn try_check(action: &Action, is_common: bool) -> TryCheck {
    match action {
        // A mouse action without its point is reported when it runs.
        Action::Mouse { .. } => click_at(action).map_or(TryCheck::Nothing, TryCheck::Click),
        Action::Sequence { steps } => match steps.first().and_then(click_at) {
            Some(at) => TryCheck::Click(at),
            None if is_common => TryCheck::NotPatty,
            None => TryCheck::ProfileApp,
        },
        _ => TryCheck::Nothing,
    }
}

/// What was found when the countdown ended, for the check `try_check` asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrySeen {
    Nothing,
    /// The point and Patty's main window (None while it is hidden or minimized).
    Click((f64, f64), Option<Frame>),
    ProfileAppInFront(bool),
    PattyInFront(bool),
}

/// The message for not running, or None to run. `app` is the app of the profile being tried.
pub fn try_refusal(seen: TrySeen, app: Option<&str>) -> Option<String> {
    let advice = match seen {
        TrySeen::Click(p, Some(frame)) if frame.contains(p) => {
            t("Pattyのウィンドウを、クリックする位置と重ならないようにしてください").to_string()
        }
        TrySeen::ProfileAppInFront(false) => {
            tf!(
                "{}を前面に表示してください",
                app.unwrap_or(t("プロファイルのアプリケーション"))
            )
        }
        TrySeen::PattyInFront(true) => {
            t("Patty以外のアプリケーションを前面に表示してください").to_string()
        }
        _ => return None,
    };
    Some(tf!("実行できませんでした。{advice}"; advice = advice))
}

/// Broken-down local wall-clock timestamp used for dynamic text placeholders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 = Sunday .. 6 = Saturday.
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[cfg(unix)]
pub fn local_now() -> LocalDateTime {
    // POSIX `struct tm` begins with 9 `c_int` fields; trailing padding covers BSD/macOS
    // extensions (`tm_gmtoff`, `tm_zone`) so `localtime_r` never writes out of bounds.
    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        _extra: [usize; 4],
    }
    unsafe extern "C" {
        fn time(tloc: *mut i64) -> i64;
        fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
    }
    unsafe {
        let mut secs: i64 = 0;
        time(&mut secs);
        let mut tm = std::mem::zeroed::<Tm>();
        if !localtime_r(&secs, &mut tm).is_null() {
            return LocalDateTime {
                year: tm.tm_year + 1900,
                month: (tm.tm_mon + 1).max(1) as u32,
                day: tm.tm_mday.max(1) as u32,
                weekday: tm.tm_wday.clamp(0, 6) as u32,
                hour: tm.tm_hour.max(0) as u32,
                minute: tm.tm_min.max(0) as u32,
                second: tm.tm_sec.max(0) as u32,
            };
        }
    }
    LocalDateTime {
        year: 1970,
        month: 1,
        day: 1,
        weekday: 4,
        hour: 0,
        minute: 0,
        second: 0,
    }
}

#[cfg(target_os = "windows")]
pub fn local_now() -> LocalDateTime {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        year: 1970,
        month: 1,
        day_of_week: 0,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    LocalDateTime {
        year: st.year as i32,
        month: st.month as u32,
        day: st.day as u32,
        weekday: (st.day_of_week as u32).min(6),
        hour: st.hour as u32,
        minute: st.minute as u32,
        second: st.second as u32,
    }
}

/// Expands `{datetime}`, `{date}`, `{time}`, `{yyyy}`, `{yy}`, `{MMM}` (Dec), `{MM}`, `{dd}`, `{day}` (no zero before
/// it), `{weekday}` (in the language of the app), `{HH}`, `{mm}`, `{ss}` in a single pass. Unknown `{...}` sequences are kept as-is.
pub fn expand_text_template(template: &str, now: LocalDateTime) -> String {
    expand_in(template, now, crate::i18n::current())
}

fn expand_in(template: &str, now: LocalDateTime, lang: &str) -> String {
    const WEEKDAYS_JA: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
    const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS_EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let weekdays = if lang == "ja" {
        WEEKDAYS_JA
    } else {
        WEEKDAYS_EN
    };
    if !template.contains('{') {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let token = &after_open[..close];
        // If another '{' appears before '}', emit up to that '{' literally so "{{datetime}}"
        // still expands the inner "{datetime}".
        if let Some(nested) = token.find('{') {
            out.push_str(&rest[open..open + 1 + nested]);
            rest = &rest[open + 1 + nested..];
            continue;
        }
        let replaced = match token {
            "datetime" => Some(format!(
                "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
                now.year, now.month, now.day, now.hour, now.minute, now.second
            )),
            "date" => Some(format!("{:04}-{:02}-{:02}", now.year, now.month, now.day)),
            "time" => Some(format!(
                "{:02}-{:02}-{:02}",
                now.hour, now.minute, now.second
            )),
            "yyyy" => Some(format!("{:04}", now.year)),
            "yy" => Some(format!("{:02}", now.year.rem_euclid(100))),
            "MM" => Some(format!("{:02}", now.month)),
            "MMM" => Some(MONTHS_EN[(now.month as usize + 11) % 12].to_string()),
            "dd" => Some(format!("{:02}", now.day)),
            "day" => Some(now.day.to_string()),
            "weekday" => Some(weekdays[(now.weekday as usize) % 7].to_string()),
            "HH" => Some(format!("{:02}", now.hour)),
            "mm" => Some(format!("{:02}", now.minute)),
            "ss" => Some(format!("{:02}", now.second)),
            _ => None,
        };
        match replaced {
            Some(val) => out.push_str(&val),
            None => {
                out.push('{');
                out.push_str(token);
                out.push('}');
            }
        }
        rest = &after_open[close + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_datetime_tokens_and_preserves_unknown_braces() {
        let now = LocalDateTime {
            year: 2026,
            month: 12,
            day: 4,
            weekday: 5, // Friday
            hour: 19,
            minute: 5,
            second: 9,
        };
        assert_eq!(
            expand_text_template("{datetime}.psd", now),
            "2026-12-04_19-05-09.psd"
        );
        assert_eq!(
            expand_text_template("{date} / {time}", now),
            "2026-12-04 / 19-05-09"
        );
        assert_eq!(
            expand_text_template(
                "{yy}{MM}{dd}_{yyyy}年{MM}月{dd}日({weekday}) {HH}:{mm}",
                now
            ),
            "261204_2026年12月04日(金) 19:05"
        );
        assert_eq!(
            expand_text_template("sketch_{yyyy}{MM}{dd}_{HH}{mm}{ss}", now),
            "sketch_20261204_190509"
        );
        assert_eq!(
            expand_text_template("plain text {unknown} {unclosed", now),
            "plain text {unknown} {unclosed"
        );
        assert_eq!(expand_text_template("{{{date}}}", now), "{{2026-12-04}}");
        // The same as in tests/text-template.test.mjs.
        assert_eq!(
            expand_in(
                "{MMM} {day}, {yyyy} / {day} {MMM} {yyyy} / {weekday}",
                now,
                "en"
            ),
            "Dec 4, 2026 / 4 Dec 2026 / Fri"
        );
    }

    #[test]
    fn local_now_returns_sane_calendar_values() {
        let now = local_now();
        assert!(now.year >= 2024);
        assert!((1..=12).contains(&now.month));
        assert!((1..=31).contains(&now.day));
        assert!(now.weekday <= 6);
        assert!(now.hour <= 23);
        assert!(now.minute <= 59);
        assert!(now.second <= 60);
    }

    #[test]
    fn common_profile_rejects_menu_and_menu_in_sequence() {
        let common_ctx = RunContext {
            is_common: true,
            is_windows: false,
            try_app: None,
            started_in: None,
            canceled: Arc::default(),
            abort: Arc::default(),
            patty_in_front: None,
        };
        let menu = Action::Menu {
            path: vec!["ファイル".into(), "保存".into()],
        };
        assert_eq!(
            run_with_context(&menu, &common_ctx).unwrap_err(),
            COMMON_MENU_ERROR
        );

        let seq = Action::Sequence {
            steps: vec![Action::Wait { ms: 0 }, menu],
        };
        let err = run_with_context(&seq, &common_ctx).unwrap_err();
        assert!(err.contains(COMMON_MENU_ERROR), "unexpected error: {err}");
    }

    #[test]
    fn windows_rejects_menu_and_menu_in_sequence_even_in_app_profile() {
        let win_app_ctx = RunContext {
            is_common: false,
            is_windows: true,
            try_app: Some("Notepad".into()),
            started_in: None,
            canceled: Arc::default(),
            abort: Arc::default(),
            patty_in_front: None,
        };
        let menu = Action::Menu {
            path: vec!["ファイル".into(), "保存".into()],
        };
        assert_eq!(
            run_with_context(&menu, &win_app_ctx).unwrap_err(),
            WINDOWS_MENU_ERROR
        );

        let seq = Action::Sequence {
            steps: vec![Action::Wait { ms: 0 }, menu],
        };
        let err = run_with_context(&seq, &win_app_ctx).unwrap_err();
        assert!(err.contains(WINDOWS_MENU_ERROR), "unexpected error: {err}");
    }

    #[test]
    fn common_menu_is_unavailable_in_app_profiles_and_rejected_in_common() {
        use crate::config::{Binding, COMMON_PROFILE, Config, Profile};
        use std::collections::BTreeMap;

        let mut cfg = Config::default();
        let menu = Action::Menu {
            path: vec!["ファイル".into(), "保存".into()],
        };
        let seq = Action::Sequence {
            steps: vec![Action::Wait { ms: 0 }, menu.clone()],
        };
        cfg.profile_mut(COMMON_PROFILE).unwrap().bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                press: Some(menu),
                long_press: Some(seq),
                ..Binding::default()
            },
        );
        cfg.profiles.push(Profile {
            id: "app:csp".into(),
            name: "CLIP STUDIO PAINT".into(),
            app: Some("CLIP STUDIO PAINT".into()),
            bindings: BTreeMap::new(),
            action_sets: Default::default(),
        });

        assert!(
            cfg.effective_binding_with_source("app:csp", "fm1/btn.FX")
                .is_none()
        );
        let (binding, from_common) = cfg
            .effective_binding_with_source(COMMON_PROFILE, "fm1/btn.FX")
            .expect("binding should resolve in its own profile");
        assert!(from_common);

        let ctx = RunContext {
            is_common: from_common,
            is_windows: false,
            try_app: None,
            started_in: None,
            canceled: Arc::default(),
            abort: Arc::default(),
            patty_in_front: None,
        };
        assert_eq!(
            run_with_context(binding.press.as_ref().unwrap(), &ctx).unwrap_err(),
            COMMON_MENU_ERROR
        );
        let err = run_with_context(binding.long_press.as_ref().unwrap(), &ctx).unwrap_err();
        assert!(err.contains(COMMON_MENU_ERROR), "unexpected error: {err}");
    }

    #[test]
    fn cancel_drops_the_rest_of_a_sequence_but_not_what_comes_later() {
        let (tx, rx) = mpsc::channel::<String>();
        let exec = Executor::start(Box::new(move |key, _| {
            let _ = tx.send(key.to_string());
        }));
        // The menu step reports an error when it runs.
        let seq = |ms| Action::Sequence {
            steps: vec![
                Action::Wait { ms },
                Action::Menu {
                    path: vec!["編集".into()],
                },
            ],
        };
        let ctx = || RunContext::for_current_os(true, None);
        exec.submit("stopped", seq(300), ctx());
        thread::sleep(Duration::from_millis(50));
        exec.stop();
        exec.submit("too late", seq(1), ctx());
        exec.resume();
        exec.submit("later", seq(1), ctx());
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "later");
        assert!(rx.recv_timeout(Duration::from_millis(600)).is_err());
    }

    /// Runs `action` as a button does, and tells the errors. `front`: whether Patty is in front.
    fn run_with_patty(action: Action, front: Arc<AtomicBool>) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::channel::<String>();
        let exec = Executor::start(Box::new(move |_, e| {
            let _ = tx.send(e.to_string());
        }));
        let ctx = RunContext {
            patty_in_front: Some(PattyInFront::new(move || front.load(Ordering::SeqCst))),
            ..RunContext::for_current_os(true, None)
        };
        exec.submit("fm1/knob.1:cw", action, ctx);
        rx
    }

    /// Reports an error whenever it runs, and sends nothing.
    fn menu_step() -> Action {
        Action::Menu {
            path: vec!["編集".into()],
        }
    }

    #[test]
    fn what_still_waits_does_not_reach_patty() {
        let time = Duration::from_millis(500);
        let away = run_with_patty(menu_step(), Arc::default());
        assert!(away.recv_timeout(time).is_ok(), "it runs in another app");
        let over = run_with_patty(menu_step(), Arc::new(AtomicBool::new(true)));
        assert!(over.recv_timeout(time).is_err(), "dropped without a word");
    }

    #[test]
    fn a_macro_stops_when_patty_comes_to_the_front_while_it_waits() {
        let front = Arc::new(AtomicBool::new(false));
        let steps = vec![Action::Wait { ms: 200 }, menu_step()];
        let rx = run_with_patty(Action::Sequence { steps }, front.clone());
        thread::sleep(Duration::from_millis(50));
        front.store(true, Ordering::SeqCst);
        let e = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(e, format!("STEP 2: {APP_SWITCHED_ERROR}"));
    }

    #[test]
    fn trying_an_action_does_not_ask_for_patty() {
        assert!(!RunContext::for_current_os(true, None).would_reach_patty(&menu_step()));
    }

    #[test]
    fn a_wait_and_what_types_nothing_go_on_over_patty() {
        let ctx = RunContext {
            patty_in_front: Some(PattyInFront::new(|| true)),
            ..RunContext::for_current_os(true, None)
        };
        assert!(!ctx.would_reach_patty(&Action::Wait { ms: 1 }));
        assert!(!ctx.would_reach_patty(&Action::Memo));
        assert!(ctx.would_reach_patty(&Action::Text { text: "a".into() }));
    }

    fn running(id: u64, button: &str, is_macro: bool) -> Running {
        Running {
            id,
            button: button.into(),
            is_macro,
            abort: Arc::default(),
        }
    }

    #[test]
    fn abort_takes_out_every_macro_of_the_button_and_nothing_else() {
        let mut active = ActiveRuns::new();
        active.insert("fm1/btn.A".into(), running(1, "fm1/btn.A", true));
        active.insert("fm1/btn.A#long".into(), running(2, "fm1/btn.A", true));
        active.insert("fm1/btn.B".into(), running(3, "fm1/btn.B", true));
        active.insert("fm1/btn.C".into(), running(4, "fm1/btn.C", false)); // music
        let flags: Vec<Arc<AtomicBool>> = ["fm1/btn.A", "fm1/btn.A#long", "fm1/btn.B"]
            .iter()
            .map(|k| active[*k].abort.clone())
            .collect();

        assert_eq!(abort_macros_of(&mut active, &["fm1/btn.A"]), 2);
        assert!(flags[0].load(Ordering::SeqCst) && flags[1].load(Ordering::SeqCst));
        assert!(!flags[2].load(Ordering::SeqCst));
        assert_eq!(abort_macros_of(&mut active, &["fm1/btn.A"]), 0);
        // Music is not a macro: pressing its button again is still just ignored.
        assert_eq!(abort_macros_of(&mut active, &["fm1/btn.C"]), 0);
        assert!(active.contains_key("fm1/btn.C"));
        assert_eq!(abort_macros_of(&mut active, &["fm1/btn.B", "fm1/btn.C"]), 1);
        assert_eq!(active.len(), 1);
    }

    #[test]
    fn same_button_stops_its_macro_and_a_new_run_keeps_its_place() {
        let (tx, rx) = mpsc::channel::<String>();
        let exec = Executor::start(Box::new(move |key, _| {
            let _ = tx.send(key.to_string());
        }));
        // The menu step reports an error if it is ever reached.
        let seq = |ms| Action::Sequence {
            steps: vec![
                Action::Wait { ms },
                Action::Menu {
                    path: vec!["編集".into()],
                },
            ],
        };
        let ctx = RunContext::for_current_os(true, None);
        exec.submit_for("fm1/btn.A", "fm1/btn.A#long", seq(2000), ctx.clone());
        exec.submit_for("fm1/btn.B", "fm1/btn.B", seq(300), ctx.clone());
        thread::sleep(Duration::from_millis(30));
        let t0 = Instant::now();
        assert!(exec.abort_macros_of("fm1/btn.A"));
        assert!(!exec.abort_macros_of("fm1/btn.A"), "already stopped");
        // A new run under the same key is not undone by the old thread ending.
        exec.submit_for("fm1/btn.A", "fm1/btn.A#long", seq(400), ctx);
        thread::sleep(Duration::from_millis(150));
        assert!(
            exec.active_sequences
                .lock()
                .unwrap()
                .contains_key("fm1/btn.A#long")
        );
        // Only the other button and the new run get to their menu step.
        let mut reached = vec![
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        ];
        reached.sort();
        assert_eq!(reached, ["fm1/btn.A", "fm1/btn.B"]);
        assert!(
            t0.elapsed() < Duration::from_millis(1500),
            "the 2 s wait was cut short"
        );
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn frame_from_physical_and_contains() {
        // macOS Retina: physical pixels over 2 are points.
        let f = Frame::from_physical(200, 100, 2560, 1600, 2.0);
        assert_eq!(
            f,
            Frame {
                x: 100.0,
                y: 50.0,
                width: 1280.0,
                height: 800.0
            }
        );
        assert!(f.contains((100.0, 50.0)));
        assert!(f.contains((1379.9, 849.9)));
        assert!(!f.contains((1380.0, 400.0)));
        assert!(!f.contains((99.9, 400.0)));
        assert!(!f.contains((500.0, 850.0)));
        // Windows: pixels as they are, also left of / above the primary display.
        let w = Frame::from_physical(-1920, -200, 1000, 700, 1.0);
        assert!(w.contains((-1500.0, 0.0)));
        assert!(!w.contains((0.0, 0.0)));
        // A broken scale does not divide by zero.
        assert_eq!(Frame::from_physical(10, 10, 10, 10, 0.0).x, 10.0);
    }

    #[test]
    fn try_check_follows_the_b07_table() {
        use crate::config::{MouseAt, MouseButton};
        let mouse = |at, x, y| Action::Mouse {
            at,
            x,
            y,
            button: MouseButton::Left,
            clicks: 1,
            display: None,
        };
        let point = mouse(MouseAt::Point, Some(10.0), Some(20.0));
        let cursor = mouse(MouseAt::Cursor, None, None);
        let text = Action::Text { text: "a".into() };
        for common in [true, false] {
            assert_eq!(
                try_check(&point, common),
                TryCheck::Click(ClickAt::Point(10.0, 20.0, None))
            );
            assert_eq!(try_check(&cursor, common), TryCheck::Click(ClickAt::Cursor));
            let first_click = Action::Sequence {
                steps: vec![cursor.clone(), text.clone()],
            };
            assert_eq!(
                try_check(&first_click, common),
                TryCheck::Click(ClickAt::Cursor)
            );
            assert_eq!(try_check(&text, common), TryCheck::Nothing);
        }
        let click_later = Action::Sequence {
            steps: vec![Action::Wait { ms: 100 }, point.clone()],
        };
        assert_eq!(try_check(&click_later, false), TryCheck::ProfileApp);
        assert_eq!(try_check(&click_later, true), TryCheck::NotPatty);
    }

    #[test]
    fn try_refusal_only_when_the_table_says_so() {
        let frame = Frame {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };
        assert!(try_refusal(TrySeen::Click((50.0, 50.0), Some(frame)), None).is_some());
        assert_eq!(
            try_refusal(TrySeen::Click((150.0, 50.0), Some(frame)), None),
            None
        );
        assert_eq!(try_refusal(TrySeen::Click((50.0, 50.0), None), None), None);
        assert!(try_refusal(TrySeen::ProfileAppInFront(false), None).is_some());
        assert_eq!(try_refusal(TrySeen::ProfileAppInFront(true), None), None);
        assert!(try_refusal(TrySeen::PattyInFront(true), None).is_some());
        assert_eq!(try_refusal(TrySeen::PattyInFront(false), None), None);
        assert_eq!(try_refusal(TrySeen::Nothing, None), None);
        for seen in [
            TrySeen::Click((1.0, 1.0), Some(frame)),
            TrySeen::ProfileAppInFront(false),
            TrySeen::PattyInFront(true),
        ] {
            let msg = try_refusal(seen, None).unwrap();
            // What happened, then what to do about it.
            let advice = msg.strip_prefix("実行できませんでした。").unwrap();
            assert!(advice.ends_with("てください"), "no advice: {advice}");
            assert!(advice.chars().count() <= 40, "too long: {advice}");
        }
        assert_eq!(
            try_refusal(TrySeen::ProfileAppInFront(false), Some("CLIP STUDIO PAINT")).unwrap(),
            "実行できませんでした。CLIP STUDIO PAINTを前面に表示してください"
        );
    }

    #[test]
    fn sequence_wait_does_not_block_other_actions() {
        let (done_tx, done_rx) = mpsc::channel::<String>();
        let exec = Executor::start(Box::new(move |key, _| {
            let _ = done_tx.send(key.to_string());
        }));
        let slow_seq = Action::Sequence {
            steps: vec![Action::Wait { ms: 400 }],
        };
        let fast_rejected_menu = Action::Menu {
            path: vec!["ファイル".into(), "保存".into()],
        };
        let common_ctx = RunContext {
            is_common: true,
            is_windows: false,
            try_app: None,
            started_in: None,
            canceled: Arc::default(),
            abort: Arc::default(),
            patty_in_front: None,
        };

        let start = Instant::now();
        exec.submit("fm1/btn.HOME", slow_seq, common_ctx.clone());
        exec.submit("fm1/btn.FX", fast_rejected_menu, common_ctx);

        let finished_key = done_rx
            .recv_timeout(Duration::from_millis(200))
            .expect("other button action should complete without waiting for the 400 ms sequence");
        assert_eq!(finished_key, "fm1/btn.FX");
        assert!(start.elapsed() < Duration::from_millis(250));
    }

    #[test]
    fn a_long_press_has_a_dedup_key_of_its_own() {
        let (err_tx, err_rx) = mpsc::channel::<String>();
        let exec = Executor::start(Box::new(move |key, _| {
            let _ = err_tx.send(key.to_string());
        }));
        let common_ctx = RunContext {
            is_common: true,
            is_windows: false,
            try_app: None,
            started_in: None,
            canceled: Arc::default(),
            abort: Arc::default(),
            patty_in_front: None,
        };
        // Tap sequence running on `fm1/btn.FX` must not block long-press sequence on `fm1/btn.FX#long`.
        let slow_tap = Action::Sequence {
            steps: vec![Action::Wait { ms: 300 }],
        };
        let failing_long = Action::Sequence {
            steps: vec![Action::Menu {
                path: vec!["ファイル".into(), "保存".into()],
            }],
        };
        exec.submit_for("fm1/btn.FX", "fm1/btn.FX", slow_tap, common_ctx.clone());
        exec.submit_for("fm1/btn.FX", "fm1/btn.FX#long", failing_long, common_ctx);
        let key = err_rx
            .recv_timeout(Duration::from_millis(200))
            .expect("long-press sequence should run concurrently with tap sequence");
        assert_eq!(key, "fm1/btn.FX");
    }
}
