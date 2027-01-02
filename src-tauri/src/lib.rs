mod actions;
mod clipboard;
mod config;
mod displays;
mod engine;
mod float;
mod float_cache;
mod home_path;
mod i18n;
mod icons;
mod transfer;
use crate::i18n::t;
use transfer::Preferences;
mod keymap;
mod layouts;
mod lcd;
mod login;
mod master;
mod memo;
mod menus;
mod midi;
mod modtap;
mod music;
mod quit;
mod runtime;
mod sender;
mod sound;
mod tray_mark;
mod update;
#[cfg(target_os = "windows")]
mod win_frame;
mod wip;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{collections::HashMap, sync::Arc};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, RunEvent, State, WindowEvent};

use config::{Binding, Config, Instance, Profile};
use runtime::{Runtime, Shared};

const WIP_WINDOW: &str = "wip";
const LCD_WINDOW: &str = "lcd";

/// For actions, which run away from the windows.
static WIP_APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

/// The page of the WIP window was asked to close and has not answered yet.
static WIP_CLOSE_ASKED: AtomicBool = AtomicBool::new(false);

async fn show_wip_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let creation = app.state::<tauri::async_runtime::Mutex<()>>();
    let _guard = creation.lock().await;

    if let Some(window) = app.get_webview_window(WIP_WINDOW) {
        if window.is_minimized()? {
            window.unminimize()?;
        }
        window.show()?;
        // Again, in case the main window missed it.
        emit_wip_state(app, true);
        return window.set_focus();
    }

    // The square preview is 720 CSS pixels with 16 beside and below it and 4 above, and 12 at the very bottom: the header is 37 high, the band under it 41 and the row at the bottom 40.
    // The page asks for its size again with `size_wip`.
    let (mut width, mut height) = (752.0_f64, 870.0_f64);
    if let Some(monitor) = app.primary_monitor()? {
        let area = monitor
            .work_area()
            .size
            .to_logical::<f64>(monitor.scale_factor());
        width = width.min(area.width);
        height = height.min(area.height);
    }
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        WIP_WINDOW,
        tauri::WebviewUrl::App("wip.html".into()),
    )
    .initialization_script(i18n::page_script())
    .title(t("WIP画像"))
    .inner_size(width, height)
    .center()
    .resizable(false)
    .maximizable(false)
    .disable_drag_drop_handler();
    // The frame of macOS rounds the corners like the main window's; its buttons are hidden, as the page has its own.
    // Windows rounds a window without a frame by itself.
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
    let window = builder.build()?;
    #[cfg(target_os = "macos")]
    hide_window_buttons(
        &window,
        &[
            objc2_app_kit::NSWindowButton::CloseButton,
            objc2_app_kit::NSWindowButton::MiniaturizeButton,
            objc2_app_kit::NSWindowButton::ZoomButton,
        ],
    );
    WIP_CLOSE_ASKED.store(false, Ordering::Relaxed);
    let wip = window.clone();
    window.on_window_event(move |event| {
        let WindowEvent::CloseRequested { api, .. } = event else {
            return;
        };
        // The save dialog belongs to this window.
        if wip::is_saving() {
            api.prevent_close();
            return;
        }
        // A second native request can close if the WebView never responded to the first.
        if WIP_CLOSE_ASKED.swap(true, Ordering::Relaxed) {
            return;
        }
        // If the page did not register a handler, use the bridge directly.
        if wip
            .eval(
                "if (window.dispatchEvent(new Event('wip-close-requested', { cancelable: true }))) {
                    window.__TAURI__.core.invoke('close_wip').catch(console.error);
                }",
            )
            .is_ok()
        {
            api.prevent_close();
        }
    });
    emit_wip_state(app, true);
    // Another app is in front when a pad is pressed.
    window.set_focus()
}

/// The main window is covered while the WIP picture window is open.
fn emit_wip_state(app: &tauri::AppHandle, open: bool) {
    if let Err(e) = app.emit_main("wip-state", open) {
        eprintln!("WIP画像の状態を知らせられませんでした: {e}");
    }
}

/// Where a window of `size` goes to lie inside the work area, moving as little as it can. The top left wins if it is too large.
fn inside_work_area(
    pos: (i32, i32),
    size: (i32, i32),
    work_pos: (i32, i32),
    work_size: (i32, i32),
) -> (i32, i32) {
    let fit = |p: i32, s: i32, w: i32, ws: i32| p.min(w + ws - s).max(w);
    (
        fit(pos.0, size.0, work_pos.0, work_size.0),
        fit(pos.1, size.1, work_pos.1, work_size.1),
    )
}

/// Sets what is seen of a window to `size`. On Windows one without a frame comes out a little higher than asked for.
fn set_seen_size(
    window: &tauri::WebviewWindow,
    size: tauri::PhysicalSize<u32>,
) -> tauri::Result<()> {
    window.set_size(size)?;
    let seen = window.inner_size()?;
    if cfg!(windows) && seen != size {
        window.set_size(tauri::PhysicalSize::new(
            (2 * size.width).saturating_sub(seen.width),
            (2 * size.height).saturating_sub(seen.height),
        ))?;
    }
    Ok(())
}

/// Gives the WIP window the size its picture needs. The top left stays, so the button that was pressed is still under the pointer.
#[tauri::command]
fn size_wip(window: tauri::WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    if !(200.0..=4000.0).contains(&width) || !(200.0..=4000.0).contains(&height) {
        return Err(
            tf!("ウィンドウの大きさが正しくありません: {width}×{height}"; width = width, height = height),
        );
    }
    let resize = || -> tauri::Result<()> {
        // Windows keeps an unseen edge around a window without a title bar: what is seen starts further in.
        let outer = window.outer_position()?;
        let pos = window.inner_position()?;
        let edge = (pos.x - outer.x, pos.y - outer.y);
        let monitor = match window.current_monitor()? {
            Some(monitor) => Some(monitor),
            None => window.primary_monitor()?,
        };
        let scale = window.scale_factor()?;
        let mut size = (
            (width * scale).round() as i32,
            (height * scale).round() as i32,
        );
        let mut to = (pos.x, pos.y);
        if let Some(monitor) = monitor {
            let area = monitor.work_area();
            let work = (area.size.width as i32, area.size.height as i32);
            size = (size.0.min(work.0), size.1.min(work.1));
            to = inside_work_area(to, size, (area.position.x, area.position.y), work);
        }
        set_seen_size(
            &window,
            tauri::PhysicalSize::new(size.0 as u32, size.1 as u32),
        )?;
        window.set_position(tauri::PhysicalPosition::new(to.0 - edge.0, to.1 - edge.1))
    };
    resize().map_err(|e| tf!("ウィンドウの大きさを変更できませんでした: {e}"; e = e))
}

#[tauri::command]
fn wip_state(app: tauri::AppHandle) -> bool {
    app.get_webview_window(WIP_WINDOW).is_some()
}

/// Opens the WIP picture window, or brings it to the front. Not for the main thread, which builds the window.
fn open_wip() -> Result<(), String> {
    let app = WIP_APP.get().ok_or(t("WIP画像の準備ができていません"))?;
    tauri::async_runtime::block_on(show_wip_window(app))
        .map_err(|e| tf!("WIP画像を開けませんでした: {e}"; e = e))
}

#[tauri::command]
fn close_wip(source: tauri::WebviewWindow) -> Result<(), String> {
    if wip::is_saving() {
        return Err(t("画像を書き出し中です。完了後にウィンドウを閉じてください").into());
    }
    source
        .destroy()
        .map_err(|e| tf!("WIP画像を閉じられませんでした: {e}"; e = e))
}

/// The page got the request to close the window and decides by itself.
#[tauri::command]
fn keep_wip_open() {
    WIP_CLOSE_ASKED.store(false, Ordering::Relaxed);
}

#[tauri::command]
fn wip_account_name(shared: State<'_, Arc<Shared>>) -> String {
    let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
    config::clean_account_name(&rt.config.wip_account_name)
}

/// Keeps the name typed in the WIP image when none is set yet, and tells the settings.
#[tauri::command]
fn name_wip_account(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Shared>>,
    name: String,
) -> Result<String, String> {
    let name = shared.name_wip_account(&name)?;
    if let Err(e) = app.emit_to("main", "wip-account-named", &name) {
        eprintln!("Patty: アカウント名を設定の画面に伝えられませんでした: {e}");
    }
    Ok(name)
}

#[tauri::command]
fn set_wip_account_name(shared: State<'_, Arc<Shared>>, name: String) -> Result<Config, String> {
    shared.set_wip_account_name(name)
}

/// Opens the window that sets the screen of the FM-1, or brings it to the front.
#[tauri::command]
async fn open_lcd(app: tauri::AppHandle) -> Result<(), String> {
    show_lcd_window(&app)
        .await
        .map_err(|e| tf!("ディスプレイ設定を開けませんでした: {e}"; e = e))
}

async fn show_lcd_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let creation = app.state::<tauri::async_runtime::Mutex<()>>();
    let _guard = creation.lock().await;

    if let Some(window) = app.get_webview_window(LCD_WINDOW) {
        if window.is_minimized()? {
            window.unminimize()?;
        }
        window.show()?;
        return window.set_focus();
    }
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        LCD_WINDOW,
        tauri::WebviewUrl::App("lcd.html".into()),
    )
    .initialization_script(i18n::page_script())
    .title(t("ディスプレイ設定"))
    .inner_size(LCD_WINDOW_SIZE.0, LCD_WINDOW_SIZE.1)
    .center()
    .resizable(false)
    .maximizable(false)
    .disable_drag_drop_handler();
    // Framed like the WIP window.
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
    let window = builder.build()?;
    #[cfg(target_os = "windows")]
    set_seen_size(
        &window,
        tauri::LogicalSize::new(LCD_WINDOW_SIZE.0, LCD_WINDOW_SIZE.1)
            .to_physical(window.scale_factor()?),
    )?;
    let events = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            emit_lcd_window(&events, false);
        }
    });
    emit_lcd_window(app, true);
    #[cfg(target_os = "macos")]
    hide_window_buttons(
        &window,
        &[
            objc2_app_kit::NSWindowButton::CloseButton,
            objc2_app_kit::NSWindowButton::MiniaturizeButton,
            objc2_app_kit::NSWindowButton::ZoomButton,
        ],
    );
    window.set_focus()
}

/// The main window is covered, and the screen on it marked, while the window for the screen is open.
fn emit_lcd_window(app: &tauri::AppHandle, open: bool) {
    lcd::window_changed();
    if let Err(e) = app.emit_main("lcd-window", open) {
        eprintln!("Patty: could not send lcd-window: {e}");
    }
}

#[tauri::command]
fn lcd_window_open(app: tauri::AppHandle) -> bool {
    app.get_webview_window(LCD_WINDOW).is_some()
}

const LCD_WINDOW_SIZE: (f64, f64) = (800.0, 421.0);

#[tauri::command]
fn close_lcd(source: tauri::WebviewWindow) -> Result<(), String> {
    lcd::draw::preview::forget();
    source
        .destroy()
        .map_err(|e| tf!("ディスプレイ設定を閉じられませんでした: {e}"; e = e))
}

/// What the screen is set to.
#[tauri::command]
fn lcd_view() -> Option<lcd::View> {
    lcd::view()
}

#[tauri::command]
fn set_lcd_settings(settings: serde_json::Value) -> Result<(), String> {
    lcd::set_settings(settings)
}

#[tauri::command]
async fn lcd_import_picture(encoded: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || lcd::import_picture(&encoded))
        .await
        .map_err(|e| tf!("ディスプレイ用の画像を処理できませんでした: {e}"; e = e))?
}

/// The images the window for the screen shows, as PNG data URLs; null for none. `slots` names the ones that change.
#[tauri::command]
async fn lcd_preview_images(
    slots: Vec<String>,
    picture: Option<String>,
    icon: Option<String>,
    cover: Option<String>,
) -> Result<(), String> {
    // Off the thread of the window: a picture takes a while to read.
    tauri::async_runtime::spawn_blocking(move || {
        lcd::draw::preview::set_images(
            &slots,
            picture.as_deref(),
            icon.as_deref(),
            cover.as_deref(),
        )
    })
    .await
    .map_err(|e| tf!("プレビューの画像を表示できませんでした: {e}"; e = e))?
}

/// The picture for the window for the screen, as RGBA: drawn as it is for the device.
#[tauri::command]
async fn lcd_preview(
    settings: serde_json::Value,
    now: [u32; 5],
    profile: Option<serde_json::Value>,
    song: Option<String>,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        lcd::draw::preview::picture(&settings, now, profile.as_ref(), song.as_deref())
    })
    .await
    .map_err(|e| tf!("プレビューを表示できませんでした: {e}"; e = e))?
    .map(tauri::ipc::Response::new)
}

#[tauri::command]
fn fm1_firmware() -> Option<String> {
    lcd::connected_firmware()
}

#[tauri::command]
fn led_mode() -> Option<lcd::led::Mode> {
    lcd::led_mode()
}

#[tauri::command(async)]
fn set_led_mode(mode: lcd::led::Mode) -> Result<(), String> {
    lcd::set_led_mode(mode)
}

/// The latest device picture for the main window.
#[tauri::command]
async fn lcd_board() -> Result<lcd::Board, String> {
    tauri::async_runtime::spawn_blocking(lcd::board)
        .await
        .map_err(|e| e.to_string())?
}

fn allows_app_command(window: &str, webview: &str, command: &str) -> bool {
    let wip_only = matches!(
        command,
        "close_wip" | "keep_wip_open" | "wip_account_name" | "name_wip_account" | "size_wip"
    );
    let lcd_only = matches!(
        command,
        "close_lcd"
            | "set_lcd_settings"
            | "lcd_preview"
            | "lcd_preview_images"
            | "lcd_import_picture"
    );
    match (window, webview) {
        ("main", "main") => !wip_only && !lcd_only,
        (WIP_WINDOW, WIP_WINDOW) => wip_only,
        (LCD_WINDOW, LCD_WINDOW) => lcd_only || command == "lcd_view",
        _ => false,
    }
}

const MENU_QUIT: &str = "file_quit";
#[cfg(target_os = "macos")]
const MENU_CLOSE_WINDOW: &str = "close_window";
const TRAY_ID: &str = "patty";
const TRAY_OPEN: &str = "tray_open";
const TRAY_UPDATE: &str = "tray_update";
const TRAY_QUIT: &str = "tray_quit";
#[cfg(any(target_os = "macos", target_os = "windows"))]
const TRAY_SETTINGS: &str = "tray_settings";
/// Followed by the id of the device.
const TRAY_FLOAT: &str = "tray_float:";
const TRAY_HELP: &str = "tray_help_usage";
const TRAY_REPORT_BUG: &str = "tray_help_report_bug";
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigIoEvent {
    log: Option<String>,
    error: Option<String>,
}

/// The current list of MIDI input ports (the window also receives `ports` events on change).
#[tauri::command]
fn midi_ports(state: State<'_, Arc<midi::MidiState>>) -> Vec<midi::PortInfo> {
    state.ports()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigView {
    config: Config,
    path: String,
    /// Set when the file on disk could not be read (it is left untouched until the next change).
    problem: Option<String>,
    /// The home folder, which `~` typed for a path stands for.
    home: Option<String>,
}

struct LoadProblem(Option<String>);

#[tauri::command]
fn get_config(shared: State<'_, Arc<Shared>>, problem: State<'_, LoadProblem>) -> ConfigView {
    let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
    ConfigView {
        config: rt.config.clone(),
        path: rt.path().display().to_string(),
        // Once something was saved the file is good again; the page may be loaded anew.
        problem: problem.0.clone().filter(|_| rt.load_failed()),
        home: home_directory(),
    }
}

#[tauri::command]
fn set_binding(
    shared: State<'_, Arc<Shared>>,
    profile: Option<String>,
    key: String,
    binding: Option<Binding>,
) -> Result<Config, String> {
    shared.set_binding(profile, key, binding)
}

#[tauri::command]
fn set_bindings(
    shared: State<'_, Arc<Shared>>,
    profile: Option<String>,
    updates: HashMap<String, Option<Binding>>,
) -> Result<Config, String> {
    shared.set_bindings(profile, updates)
}

#[tauri::command]
fn set_profiles(shared: State<'_, Arc<Shared>>, profiles: Vec<Profile>) -> Result<Config, String> {
    shared.set_profiles(profiles)
}

#[tauri::command]
fn decline_device(
    shared: State<'_, Arc<Shared>>,
    unit: Option<String>,
    layout: Option<String>,
) -> Result<Config, String> {
    shared.decline_device(unit, layout)
}

#[tauri::command]
fn set_devices(shared: State<'_, Arc<Shared>>, devices: Vec<Instance>) -> Result<Config, String> {
    shared.set_devices(devices)
}

/// Small JSON kept in the public repository; edited by hand on each release (owner 12-03).
/// Shape: `{"format":"padkey-latest","version":"0.2.0","url":"https://github.com/smememe/patty/releases/latest"}`.
const LATEST_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/smememe/patty/main/latest.json";
const LATEST_MANIFEST_FORMAT: &str = "padkey-latest";
/// Page opened when the manifest gives no usable URL.
const RELEASES_PAGE_URL: &str = "https://github.com/smememe/patty/releases";
/// The manual: on the site in Japanese, the README in any other language.
const HELP_URL_JA: &str = "https://www.smeagol-kob.com/patty/manual/";
const HELP_URL_EN: &str = "https://github.com/smememe/patty#readme";

fn help_url(japanese: bool) -> &'static str {
    if japanese { HELP_URL_JA } else { HELP_URL_EN }
}
/// What to check before writing the firmware for the FM-1, and how.
const FIRMWARE_URL: &str = "https://github.com/smememe/fm1-macropad-patch/blob/main/README.ja.md";
/// Leads on to the form, which needs no account. The page is ours, so the form can be moved
/// without a new version of the app.
const FEEDBACK_URL: &str = "https://smememe.github.io/patty/feedback.html";

/// The name and version of the system, as in "macOS 26.6.2" or "Windows 11 (26100)".
#[cfg(target_os = "macos")]
fn system_name() -> String {
    let v = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    format!(
        "macOS {}.{}.{}",
        v.majorVersion, v.minorVersion, v.patchVersion
    )
}
#[cfg(target_os = "windows")]
fn system_name() -> String {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` lives on this stack and tells its own size.
    if unsafe { RtlGetVersion(&mut info) }.is_err() {
        return "Windows".into();
    }
    windows_name(info.dwMajorVersion, info.dwBuildNumber)
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn system_name() -> String {
    std::env::consts::OS.into()
}
/// Windows 11 still calls itself 10; only the build tells them apart.
#[cfg(any(test, target_os = "windows"))]
fn windows_name(major: u32, build: u32) -> String {
    let name = if major == 10 && build >= 22000 {
        11
    } else {
        major
    };
    format!("Windows {name} ({build})")
}

/// Tells the version of the app and of the system, and the language to ask in. Nothing else.
fn feedback_url() -> String {
    match tauri::Url::parse_with_params(
        FEEDBACK_URL,
        [
            ("v", env!("CARGO_PKG_VERSION")),
            ("os", &system_name()),
            ("lang", i18n::current()),
        ],
    ) {
        Ok(url) => url.into(),
        Err(e) => {
            eprintln!("could not add the versions to {FEEDBACK_URL}: {e}");
            FEEDBACK_URL.into()
        }
    }
}
/// The About panel of macOS cuts long text off, so the full notice stays in the README.
const COPYRIGHT: &str = "© 2026 smememe
PolyForm Shield 1.0.0

FM-1・SMC-PAD Pocket は各メーカーの製品です。
Pattyは各メーカーとは関係ありません。";
const MENU_HELP: &str = "help_usage";
const MENU_REPORT_BUG: &str = "help_report_bug";

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
    autostart: bool,
    show_in_dock: bool,
    is_macos: bool,
    /// Ports say which unit they belong to: devices of one model are told apart by it (F-01).
    device_units: bool,
    /// Japanese (JIS) keyboard: the page names keys by what is printed on them.
    is_jis_keyboard: bool,
    version: String,
    language: &'static str,
    system_language: &'static str,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    current: String,
    latest: Option<String>,
    has_update: bool,
    /// This version has a fault bad enough that the app offers the update by itself.
    critical: bool,
    url: String,
}

fn parse_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// Puts a finished file in the place of `to`. On Windows a virus scanner or a sync client can hold a file for a
/// moment after it was written; that must not cost the user what was just saved.
pub(crate) fn replace_file(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    for wait in [10, 20, 40, 80, 150] {
        match std::fs::rename(from, to) {
            // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    std::fs::rename(from, to)
}

/// Writes through a temporary file, so a crash cannot leave a half-written one.
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);

    // A name of its own, and only when it is free: what the user has next to an export stays.
    let mut name = path
        .file_name()
        .ok_or(t("保存先の名前がありません"))?
        .to_owned();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = path.with_file_name(name);
    let mut file = std::fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file); // Windows does not rename an open file
            replace_file(&tmp, path)
        })
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
}

/// Whether the app may open this URL in the browser: the GitHub repository.
fn is_allowed_external_url(url: &str) -> bool {
    // Parsed first, so that `..` cannot lead to another repository.
    let Ok(url) = tauri::Url::parse(url) else {
        return false;
    };
    url.origin().ascii_serialization() == "https://github.com"
        && url.username().is_empty()
        && url
            .path()
            .strip_prefix("/smememe/patty")
            .is_some_and(|after| after.is_empty() || after.starts_with('/'))
}

/// The updater's names: "darwin-aarch64", or with the kind of package after it.
fn is_this_platform(key: &str) -> bool {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        os => os,
    };
    key.strip_prefix(&format!("{os}-{}", std::env::consts::ARCH))
        .is_some_and(|after| after.is_empty() || after.starts_with('-'))
}

const LATEST_UNKNOWN: &str = "最新バージョンの情報を取得できませんでした";

/// Turns the manifest body into the update state for `current`.
fn parse_latest_manifest(body: &str, current: &str) -> Result<UpdateInfo, String> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| {
        eprintln!("Patty: latest.json could not be read: {e}");
        t(LATEST_UNKNOWN).to_string()
    })?;
    if json.get("format").and_then(|v| v.as_str()) != Some(LATEST_MANIFEST_FORMAT) {
        return Err(t(LATEST_UNKNOWN).into());
    }
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| parse_semver(v).is_some())
        .ok_or(t("最新バージョンの番号を取得できませんでした"))?;
    let url = json
        .get("url")
        .and_then(|v| v.as_str())
        .filter(|u| is_allowed_external_url(u))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();
    // A version can come out for some computers only. The list is missing while there is only the page.
    let for_this_computer = json
        .get("platforms")
        .and_then(|v| v.as_object())
        .is_none_or(|p| p.keys().any(|key| is_this_platform(key)));
    let has_update = for_this_computer && is_newer_version(current, version);
    Ok(UpdateInfo {
        current: current.to_string(),
        latest: Some(format!("v{}", version.trim_start_matches(['v', 'V']))),
        has_update,
        critical: has_update
            && json
                .get("criticalBelow")
                .and_then(|v| v.as_str())
                .is_some_and(|below| is_newer_version(current, below)),
        url,
    })
}

fn fetch_latest_release() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let curl = if cfg!(target_os = "macos") {
        "/usr/bin/curl"
    } else {
        "curl"
    };
    let mut cmd = std::process::Command::new(curl);
    cmd.args([
        "-q", // without the settings in ~/.curlrc; it must come first
        "-sS",
        "-L",
        "--proto",
        "=https",
        "--max-time",
        "8",
        "--max-filesize",
        "1000000",
        "-w",
        "\n%{http_code}",
        "-H",
        &format!("User-Agent: Patty/{current}"),
        LATEST_MANIFEST_URL,
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .output()
        .map_err(|e| tf!("アップデートを確認できませんでした: {e}"; e = e))?;
    if !output.status.success() {
        return Err(t(
            "最新バージョンの情報を取得できませんでした。ネットワーク接続を確認してください",
        )
        .into());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (body, status_str) = text.rsplit_once('\n').unwrap_or((text.as_ref(), ""));
    let status = status_str.trim().parse::<u16>().unwrap_or(0);
    if status == 404 {
        // Not published yet (the repository is still private or latest.json is missing).
        return Ok(UpdateInfo {
            current,
            latest: None,
            has_update: false,
            critical: false,
            url: RELEASES_PAGE_URL.into(),
        });
    }
    if !(200..300).contains(&status) {
        return Err(tf!("アップデートを確認できませんでした (HTTP {status})"; status = status));
    }
    parse_latest_manifest(body, &current)
}

#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let info = tauri::async_runtime::spawn_blocking(fetch_latest_release)
        .await
        .map_err(|e| e.to_string())??;
    if let Err(e) = mark_update_in_tray(&app, &info) {
        eprintln!("Patty: could not mark the update in the tray: {e}");
    }
    *LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner()) = Some(info.clone());
    Ok(info)
}

static LAST_CHECK: Mutex<Option<UpdateInfo>> = Mutex::new(None);
static OFFERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn latest_check() -> Option<UpdateInfo> {
    let mut info = LAST_CHECK
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()?;
    info.critical &= !OFFERED.load(std::sync::atomic::Ordering::Relaxed);
    Some(info)
}
#[tauri::command]
fn update_offered() {
    OFFERED.store(true, std::sync::atomic::Ordering::Relaxed);
}
fn due(now: u64, last: Option<u64>) -> bool {
    last.is_none_or(|t| now.saturating_sub(t) >= 86400)
}
#[test]
fn check_times() {
    assert!(due(0, None));
    assert!(due(3600, None));
    assert!(!due(86409, Some(10)));
    assert!(due(86410, Some(10)));
}
fn start_checks(app: tauri::AppHandle) {
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    let started = Instant::now();
    std::thread::spawn(move || {
        let now = || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        };
        let mut last = None;
        loop {
            if due(now(), last) {
                match tauri::async_runtime::block_on(check_update(app.clone())) {
                    Ok(info) => {
                        last = Some(now());
                        // Not when the window was closed since launch: that was the user's choice.
                        let open = info.critical
                            && started.elapsed() < Duration::from_secs(60)
                            && CLOSE_ASKED.load(Ordering::SeqCst) == 0;
                        if open {
                            show_main_window(&app);
                        }
                        if let Err(e) = app.emit_main("update-checked", ()) {
                            diag_log(&e.to_string());
                        }
                    }
                    Err(e) => diag_log(&format!("update check: {e}")),
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

/// The tray menu, and the item at its top while a newer version is out.
struct TrayUpdate {
    menu: Menu<tauri::Wry>,
    item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

/// The cheat sheet switches in the tray menu, below 「設定…」.
struct TrayFloats {
    menu: Menu<tauri::Wry>,
    shown: Mutex<Option<FloatItems>>,
}

struct FloatItems {
    devices: Vec<float::Device>,
    root: MenuItemKind<tauri::Wry>,
    checks: Vec<CheckMenuItem<tauri::Wry>>,
}

const TRAY_FLOAT_TITLE: &str = "チートシートを表示";

impl FloatItems {
    /// One device: a single item. More: a submenu with one for each.
    fn new(app: &tauri::AppHandle, devices: &[(float::Device, bool)]) -> tauri::Result<Self> {
        let single = devices.len() == 1;
        let checks = devices
            .iter()
            .map(|(d, on)| {
                let id = format!("{TRAY_FLOAT}{}", d.id);
                // "&" would underline the next letter on Windows.
                let name = d.name.replace('&', "&&");
                let text = if single { t(TRAY_FLOAT_TITLE) } else { &name };
                CheckMenuItem::with_id(app, id, text, true, *on, None::<&str>)
            })
            .collect::<tauri::Result<Vec<_>>>()?;
        let root = if single {
            MenuItemKind::Check(checks[0].clone())
        } else {
            let sub = Submenu::new(app, t(TRAY_FLOAT_TITLE), true)?;
            for check in &checks {
                sub.append(check)?;
            }
            MenuItemKind::Submenu(sub)
        };
        Ok(FloatItems {
            devices: devices.iter().map(|(d, _)| d.clone()).collect(),
            root,
            checks,
        })
    }
}

/// Brings the switches in the tray in line with the cheat sheets. Main thread only.
pub(crate) fn show_floats_in_tray(app: &tauri::AppHandle) {
    fn update(app: &tauri::AppHandle, state: &TrayFloats) -> tauri::Result<()> {
        let now = float::devices();
        let mut shown = state.shown.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(items) = shown.as_ref()
            && items.devices.iter().eq(now.iter().map(|(d, _)| d))
        {
            for (check, (_, on)) in items.checks.iter().zip(&now) {
                check.set_checked(*on)?;
            }
            return Ok(());
        }
        if let Some(items) = shown.take() {
            state.menu.remove(&items.root)?;
        }
        if now.is_empty() {
            return Ok(());
        }
        let items = FloatItems::new(app, &now)?;
        // The item for a newer version can be above.
        let settings = state
            .menu
            .items()?
            .iter()
            .position(|i| i.id() == TRAY_SETTINGS);
        state
            .menu
            .insert(&items.root, settings.map_or(1, |at| at + 1))?;
        *shown = Some(items);
        Ok(())
    }
    if let Some(state) = app.try_state::<TrayFloats>()
        && let Err(e) = update(app, &state)
    {
        eprintln!("Patty: could not update the cheat sheets in the tray: {e}");
    }
}

/// Sets what the MASTER knob is for (master.rs).
fn set_by_master(what: master::MasterSwitch, turn: master::Turn) -> Result<(), String> {
    use master::{MasterSwitch, Turn};
    match (what, turn) {
        (MasterSwitch::Light, Turn::Step(step)) => lcd::set_by_step(lcd::Stepped::Light, step),
        (MasterSwitch::Main, Turn::Step(step)) => lcd::set_by_step(lcd::Stepped::Main, step),
        (MasterSwitch::Strips, Turn::Step(step)) => lcd::set_by_step(lcd::Stepped::Strips, step),
        (MasterSwitch::Size, Turn::Glide(turn)) => float::set_by_level(float::Levelled::Size, turn),
        (MasterSwitch::Opacity, Turn::Glide(turn)) => {
            float::set_by_level(float::Levelled::Opacity, turn)
        }
        _ => Ok(()),
    }
}

fn toggle_float_from_tray(app: &tauri::AppHandle, id: &str) {
    let on = float::devices().iter().any(|(d, on)| d.id == id && *on);
    if let Err(e) = float::set_device(id, !on, front_profile(app)) {
        eprintln!("Patty: could not switch the cheat sheet: {e}");
    } else if !on && !float::has_picture(id) {
        // The window makes the pictures.
        show_main_window(app);
    }
    // The click has flipped the mark by itself.
    show_floats_in_tray(app);
}

fn mark_update_in_tray(app: &tauri::AppHandle, info: &UpdateInfo) -> tauri::Result<()> {
    let found = info.has_update && info.latest.is_some();
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray_mark::show(&tray, found)?;
    }
    let Some(state) = app.try_state::<TrayUpdate>() else {
        return Ok(());
    };
    let mut shown = state.item.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(item) = shown.take() {
        state.menu.remove(&item)?;
    }
    if found {
        let text = t("最新バージョンに更新");
        let item = MenuItem::with_id(app, TRAY_UPDATE, text, true, None::<&str>)?;
        state.menu.insert(&item, 0)?;
        *shown = Some(item);
    }
    Ok(())
}

#[tauri::command]
fn open_firmware_page() -> Result<(), String> {
    sender::open_url(FIRMWARE_URL)
}

#[tauri::command]
fn open_release_url(url: String) -> Result<(), String> {
    if !is_allowed_external_url(&url) {
        return Err(t("許可されていないURLです").into());
    }
    sender::open_url(&url)
}

/// The main page has done what it could; `saved` is false when something could not be saved.
#[tauri::command]
fn confirm_quit(app: tauri::AppHandle, id: u64, saved: bool) {
    quit::answer(&app, id, saved);
}

/// Set by the tray's 「設定…」; taken (and cleared) by the page, so the request survives a window recreate.
static OPEN_SETTINGS_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The same for the tray's 「最新バージョンに更新」.
static OPEN_UPDATE_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn take_open_update() -> bool {
    OPEN_UPDATE_PENDING.swap(false, std::sync::atomic::Ordering::SeqCst)
}

#[tauri::command]
fn take_open_settings() -> bool {
    OPEN_SETTINGS_PENDING.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// A-05: the profile of the app that was in front when the tray opened the hidden window; taken
/// (and cleared) by the page like the flags above.
static OPEN_PROFILE_PENDING: Mutex<Option<String>> = Mutex::new(None);

#[tauri::command]
fn take_open_profile() -> Option<String> {
    OPEN_PROFILE_PENDING
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
}

/// The profile in use for the app in front. None while that is Patty itself.
fn front_profile(app: &tauri::AppHandle) -> Option<String> {
    #[cfg(target_os = "windows")]
    let front = menus::query_external_frontmost_app()?;
    #[cfg(not(target_os = "windows"))]
    let front = menus::frontmost_app_now()?;
    // The file is patty.exe on Windows, and the product is Patty.
    if front.eq_ignore_ascii_case(&app.package_info().name) {
        return None;
    }
    Some(app.try_state::<Arc<Shared>>()?.profile_for_app(&front))
}

/// The tray's 「開く」: a window that was closed comes back showing the profile of the app the
/// user was in (A-05). One that is already on screen is only brought forward.
fn open_main_from_tray(app: &tauri::AppHandle) {
    let hidden = app
        .get_webview_window("main")
        .is_none_or(|w| !w.is_visible().unwrap_or(false));
    if hidden {
        // None too: an older request the page has not taken yet is not for this opening.
        *OPEN_PROFILE_PENDING
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = front_profile(app);
    }
    show_main_window(app);
    if hidden {
        let _ = app.emit_main("open-profile", ());
    }
}

#[tauri::command]
fn get_app_settings(app: tauri::AppHandle, shared: State<'_, Arc<Shared>>) -> AppSettings {
    let autostart = login::is_on(&app);
    let show_in_dock = shared
        .rt
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .config
        .show_in_dock;
    AppSettings {
        autostart,
        show_in_dock,
        is_macos: cfg!(target_os = "macos"),
        device_units: midi::TELLS_UNITS,
        is_jis_keyboard: keymap::is_jis_keyboard(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        language: i18n::current(),
        system_language: i18n::system(),
    }
}

/// Starts Patty again. Its pages have saved what they had by now.
#[cfg(not(target_os = "windows"))]
fn restart_app(app: &tauri::AppHandle) {
    app.request_restart();
}

/// Tells the next Patty which browser process of WebView2 to wait for (`wait_for_old_browser`).
#[cfg(target_os = "windows")]
const OLD_BROWSER: &str = "PATTY_OLD_BROWSER";

/// WebView2 outlives the app by several seconds, and a Patty that starts meanwhile waits some 20 seconds for its window
/// (VM, 12-31). It does not end before the app does, so it is the next Patty that waits for it.
#[cfg(target_os = "windows")]
fn restart_app(app: &tauri::AppHandle) {
    let app = app.clone();
    // Not on the main thread, which has to answer.
    std::thread::spawn(move || {
        if let Some(pid) = browser_process(&app) {
            // The next Patty inherits it.
            unsafe { std::env::set_var(OLD_BROWSER, pid.to_string()) };
        }
        for window in app.webview_windows().into_values() {
            if let Err(e) = window.destroy() {
                diag_log(&format!("restart_close_failed: {e}"));
            }
        }
        app.request_restart();
    });
}

/// The browser process of WebView2 that draws the windows.
#[cfg(target_os = "windows")]
fn browser_process(app: &tauri::AppHandle) -> Option<u32> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.webview_windows()
        .into_values()
        .next()?
        .with_webview(move |view| {
            let mut pid = 0u32;
            let read = unsafe {
                view.controller()
                    .CoreWebView2()
                    .and_then(|v| v.BrowserProcessId(&mut pid))
            };
            let _ = tx.send(read.is_ok().then_some(pid));
        })
        .ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(3)).ok()?
}

/// Before the first window, and only after `restart_app`. Its pages were closed by then: it gets a moment to write
/// what they stored, and is ended when it stays.
#[cfg(target_os = "windows")]
fn wait_for_old_browser() {
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
    };
    const GRACE_MS: u32 = 3_000;
    const END_MS: u32 = 2_000;
    let Ok(pid) = std::env::var(OLD_BROWSER) else {
        return;
    };
    // Good for this start only: not for a later one, nor for the apps Patty opens.
    unsafe { std::env::remove_var(OLD_BROWSER) };
    let Ok(pid) = pid.parse() else {
        return;
    };
    let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE;
    // Gone already when it cannot be opened.
    let Ok(process) = (unsafe { OpenProcess(access, false, pid) }) else {
        return;
    };
    let process = unsafe { windows::core::Owned::new(process) };
    let mut name = [0u16; 1024];
    let mut len = name.len() as u32;
    let named = unsafe {
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(name.as_mut_ptr()),
            &mut len,
        )
    };
    // The number can belong to another program by now.
    let is_browser = named.is_ok()
        && String::from_utf16_lossy(&name[..len as usize])
            .to_lowercase()
            .ends_with("\\msedgewebview2.exe");
    if !is_browser {
        return;
    }
    let ended = |ms| unsafe { WaitForSingleObject(*process, ms) } == WAIT_OBJECT_0;
    if ended(GRACE_MS) {
        diag_log("old_browser_gone");
        return;
    }
    if let Err(e) = unsafe { TerminateProcess(*process, 0) } {
        diag_log(&format!("old_browser_end_failed: {e}"));
        return;
    }
    diag_log(&format!("old_browser_ended={}", ended(END_MS)));
}

/// Starts Patty again in that language. What is typed in the page is saved by the page first.
#[tauri::command]
fn set_language(app: tauri::AppHandle, language: String) -> Result<(), String> {
    i18n::choose(&language)?;
    restart_app(&app);
    Ok(())
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, on: bool) -> Result<bool, String> {
    if let Err(e) = login::set(&app, on) {
        let msg = tf!("ログイン時の起動を切り替えられませんでした: {e}"; e = e);
        eprintln!("Patty: {msg}");
        return Err(msg);
    }
    Ok(login::is_on(&app))
}

#[tauri::command]
fn set_show_in_dock(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Shared>>,
    on: bool,
) -> Result<Config, String> {
    #[cfg(target_os = "macos")]
    {
        let next = shared.set_show_in_dock(on)?;
        apply_dock_policy(&app, next.show_in_dock);
        if let Some(w) = app.get_webview_window("main")
            && w.is_visible().unwrap_or(false)
        {
            show_main_window(&app);
        }
        Ok(next)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, on);
        Ok(shared
            .rt
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .config
            .clone())
    }
}

#[tauri::command]
fn set_long_press_ms(shared: State<'_, Arc<Shared>>, ms: u32) -> Result<Config, String> {
    shared.set_long_press_ms(ms)
}

/// How far the MASTER knob is turned, 0 to 127 (the window also receives `master-turned`).
#[tauri::command]
fn master_turn(shared: State<'_, Arc<Shared>>) -> Option<u8> {
    shared.master_turn()
}

#[tauri::command]
fn set_master_switch(
    shared: State<'_, Arc<Shared>>,
    what: master::MasterSwitch,
) -> Result<Config, String> {
    let config = shared.set_master_switch(what)?;
    if what != master::MasterSwitch::Strips {
        master::wait_until_set();
        lcd::show_strips()?;
    }
    Ok(config)
}

/// Lets the user choose an application from the Applications / Program Files folder for an app-specific profile.
#[tauri::command]
async fn pick_app(app: tauri::AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let dir = if cfg!(target_os = "macos") {
        "/Applications"
    } else if cfg!(target_os = "windows") {
        r"C:\Program Files"
    } else {
        ""
    };
    let mut dialog = app
        .dialog()
        .file()
        .set_title(t("プロファイルを追加するアプリケーションを選択"));
    if !dir.is_empty() {
        dialog = dialog.set_directory(dir);
    }
    #[cfg(target_os = "windows")]
    {
        dialog = dialog.add_filter(t("アプリケーション"), &["exe"]);
    }
    let path = dialog
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string())?;
    menus::picked_app_name(&path)
}

/// Lets the user choose an application or file, or a folder, for an "open" action. None when cancelled.
#[tauri::command]
async fn pick_path(app: tauri::AppHandle, folder: bool) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    if folder {
        return app
            .dialog()
            .file()
            .set_title(t("開くフォルダを選択"))
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.display().to_string());
    }
    let dir = if cfg!(target_os = "macos") {
        "/Applications"
    } else {
        ""
    };
    let mut dialog = app
        .dialog()
        .file()
        .set_title(t("開くアプリケーションかファイルを選択"));
    if !dir.is_empty() {
        dialog = dialog.set_directory(dir);
    }
    dialog
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string())
}

/// Wrapper used only for exported config JSON files so custom icon PNGs travel with
/// the file without ever being written into the live `config.json` on disk.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportedConfig {
    #[serde(flatten)]
    config: Config,
    lcd: transfer::Screen,
    window: float::Settings,
    memo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    preferences: Option<Preferences>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_images: Option<std::collections::BTreeMap<String, String>>,
}

fn referenced_icon_ids(profiles: &[Profile]) -> Vec<&str> {
    let mut ids = Vec::new();
    for p in profiles {
        for b in p.bindings.values() {
            if let Some(id) = b.icon_image.as_deref() {
                ids.push(id);
            }
            if let Some(id) = b.long_icon_image.as_deref() {
                ids.push(id);
            }
        }
    }
    ids
}

fn shared_icons_dir(shared: &Shared) -> std::path::PathBuf {
    let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
    icons::icons_dir_for_config(rt.path())
}

fn home_directory() -> Option<String> {
    std::env::home_dir().and_then(|path| path.into_os_string().into_string().ok())
}

/// Parses and validates an imported settings JSON string (including bundled `iconImages`).
fn parse_imported_config(text: &str, display_path: &str) -> Result<ExportedConfig, String> {
    parse_imported_config_with_home(text, display_path, home_directory().as_deref())
}

fn parse_imported_config_with_home(
    text: &str,
    display_path: &str,
    home: Option<&str>,
) -> Result<ExportedConfig, String> {
    let raw: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| tf!("設定ファイルの形式が正しくありません ({display_path}): {e}"; display_path = display_path, e = e))?;
    let fmt = raw.get("format").and_then(|v| v.as_str());
    if fmt == Some(config::PROFILE_FORMAT) {
        return Err(
            t("プロファイル単体のファイルは読み込めません。設定全体を書き出したファイルを選択してください")
                .into(),
        );
    }
    if fmt != Some(config::FORMAT) {
        return Err(t("Pattyの設定ファイルではありません").into());
    }
    if let Some(ver) = raw.get("version").and_then(|v| v.as_u64()) {
        if ver > config::VERSION as u64 {
            return Err(t(
                "現在使用中のバージョンでは読み込めない設定ファイルです。Pattyを更新してください",
            )
            .into());
        }
        if ver != config::VERSION as u64 {
            return Err(
                tf!("このバージョンの設定ファイルには対応していません (version: {ver})"; ver = ver),
            );
        }
    }
    let mut next: ExportedConfig = serde_json::from_str(text)
        .map_err(|e| tf!("設定ファイルの形式が正しくありません ({display_path}): {e}"; display_path = display_path, e = e))?;
    home_path::expand(&mut next.config, home)?;
    next.config
        .validate()
        .and_then(|()| next.config.check_one_profile_per_app())
        .map_err(config::wrong_in_file)?;
    if raw
        .get("preferences")
        .is_some_and(serde_json::Value::is_null)
        || raw
            .get("iconImages")
            .is_some_and(serde_json::Value::is_null)
        || (next.icon_images.is_some() && next.preferences.is_none())
    {
        return Err(config::wrong_in_file(
            t("必要な設定項目が不足しています").into(),
        ));
    }
    next.validate_extra().map_err(config::wrong_in_file)?;
    Ok(next)
}

/// The settings folder and the settings.
fn settings_now(shared: &Shared) -> Result<(std::path::PathBuf, Config), String> {
    let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
    let dir = rt.path().parent().ok_or(t("設定フォルダがありません"))?;
    Ok((dir.to_owned(), rt.config.clone()))
}

fn snapshot(
    shared: &Shared,
    preferences: Preferences,
) -> Result<(std::path::PathBuf, ExportedConfig), String> {
    let (dir, cfg) = settings_now(shared)?;
    let current = ExportedConfig::capture(&dir, cfg, Some(preferences))?;
    Ok((dir, current))
}

fn import_config_from_path(
    shared: &Shared,
    src: &std::path::Path,
    preferences: Preferences,
) -> Result<Preferences, String> {
    let text = std::fs::read_to_string(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let next = parse_imported_config(&text, &src.display().to_string())?;
    let (dir, config) = settings_now(shared)?;
    let keep_current = !shared.load_failed();
    // What was just typed belongs in the backup. Nothing is written over the new files after that: a device that
    // answers during this has its answer saved, for one. Patty starts again after it.
    if !memo::hold_saves() {
        return Err(t("メモを保存できませんでした").into());
    }
    if !float::hold_saves() {
        memo::resume_saves();
        return Err(t("チートシートの設定を保存できませんでした").into());
    }
    if let Err(e) = lcd::hold_saves() {
        float::resume_saves();
        memo::resume_saves();
        return Err(e);
    }
    let restored = ExportedConfig::capture_or_default(&dir, config, Some(preferences))
        .and_then(|current| {
            next.restore(&dir, &current, keep_current, |config| {
                shared.replace_config(config).map(|_| ())
            })
        })
        .inspect_err(|_| {
            lcd::resume_saves();
            float::resume_saves();
            memo::resume_saves();
        })?;
    memo::forget_edits();
    float_cache::clear(&dir.join("float-cache"));
    Ok(restored)
}

/// Formats a Unix timestamp (seconds) as `YYYYMMDD` in JST (UTC+9) using Howard Hinnant's civil-from-days algorithm.
fn format_date_yyyymmdd(unix_secs: i64) -> String {
    let local_secs = unix_secs + 9 * 3600;
    let z = local_secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}{m:02}{d:02}")
}

fn today_yyyymmdd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_date_yyyymmdd(secs)
}

/// Exports the current settings to a JSON file chosen by the user. `None` when cancelled.
fn run_export_config(
    app: &tauri::AppHandle,
    shared: &Shared,
    preferences: Preferences,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let default_name = format!("patty-config-{}.json", today_yyyymmdd());
    let picked = app
        .dialog()
        .file()
        .set_title(t("設定を書き出す"))
        .set_file_name(&default_name)
        .add_filter("JSON", &["json"])
        .blocking_save_file()
        .and_then(|p| p.into_path().ok());
    let Some(dest) = picked else { return Ok(None) };
    // What was just typed belongs in the file.
    if !memo::flush() {
        return Err(t("メモを保存できませんでした").into());
    }
    if !float::flush() {
        return Err(t("チートシートの設定を保存できませんでした").into());
    }
    lcd::flush()?;
    let (dir, mut export) = snapshot(shared, preferences)?;
    home_path::leave_out_former(&mut export.config);
    home_path::shorten(&mut export.config, home_directory().as_deref())?;
    let missing = export.bundle_icons(&dir)?;
    export.save(&dest)?;
    if missing > 0 {
        let _ = app.emit_main(
            "config-io",
            ConfigIoEvent {
                log: Some(tf!("見つからないアイコン画像{missing}件を除いて設定を書き出しました"; missing = missing)),
                error: None,
            },
        );
    }
    Ok(Some(dest.display().to_string()))
}

/// The settings file picked last. It stays here, so the page can only have the file read that the user picked.
#[derive(Default)]
struct PickedImport(Mutex<Option<std::path::PathBuf>>);

/// Lets the user pick a settings file. The page asks before `import_config` reads it. False when cancelled.
#[tauri::command]
async fn pick_import_config(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Shared>>,
    picked: State<'_, PickedImport>,
) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    // Opens where the dated backups are, so going back to one takes no searching.
    // Nothing else is kept in that folder. Before the first backup, the dialog opens where it likes.
    let dir = {
        let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
        config::backup_dir(rt.path())
    };
    let file = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app
            .dialog()
            .file()
            .set_title(t("読み込む設定ファイルを選択"))
            .add_filter("JSON", &["json"]);
        if dir.is_dir() {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_pick_file().and_then(|p| p.into_path().ok())
    })
    .await
    .map_err(|e| e.to_string())?;
    let any = file.is_some();
    *picked.0.lock().unwrap_or_else(|p| p.into_inner()) = file;
    Ok(any)
}

#[tauri::command]
fn restart_after_import(app: tauri::AppHandle) {
    memo::forget_edits();
    restart_app(&app);
}

#[tauri::command]
async fn export_config(
    preferences: Preferences,
    app: tauri::AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<Option<String>, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || run_export_config(&app, &shared, preferences))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_config(
    preferences: Preferences,
    shared: State<'_, Arc<Shared>>,
    picked: State<'_, PickedImport>,
) -> Result<Preferences, String> {
    let src = picked
        .0
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .ok_or(t("ファイルが選択されていません"))?;
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        import_config_from_path(&shared, &src, preferences)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r)
    .map_err(|e| tf!("読み込めませんでした。{e}。設定ファイルと保存先を確認してください"; e = e))
}

const PRINT_MM_MIN: f64 = 50.0;
const PRINT_MM_MAX: f64 = 1000.0;

fn mm_to_pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}

fn validate_print_size_mm(width_mm: f64, height_mm: f64) -> Result<(f64, f64), String> {
    if !width_mm.is_finite()
        || !height_mm.is_finite()
        || !(PRINT_MM_MIN..=PRINT_MM_MAX).contains(&width_mm)
        || !(PRINT_MM_MIN..=PRINT_MM_MAX).contains(&height_mm)
    {
        return Err(t("用紙サイズが正しくありません").into());
    }
    Ok((mm_to_pt(width_mm), mm_to_pt(height_mm)))
}

#[cfg(target_os = "macos")]
fn configure_shared_print_info(
    width_pt: f64,
    height_pt: f64,
    landscape: bool,
) -> Result<(), String> {
    use std::ffi::c_void;

    #[link(name = "objc")]
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
        fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSSize {
        width: f64,
        height: f64,
    }

    unsafe {
        let pool = objc_autoreleasePoolPush();
        let result = (|| -> Result<(), String> {
            let cls = objc_getClass(c"NSPrintInfo".as_ptr());
            if cls.is_null() {
                return Err(t("印刷設定を取得できませんでした").into());
            }
            let msg_obj: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_int: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_size: unsafe extern "C" fn(*mut c_void, *mut c_void, NSSize) =
                std::mem::transmute(objc_msgSend as *const ());

            let info = msg_obj(cls, sel_registerName(c"sharedPrintInfo".as_ptr()));
            if info.is_null() {
                return Err(t("印刷設定を取得できませんでした").into());
            }
            // Always set both orientation and paperSize on every print so sharedPrintInfo
            // never retains stale values from a previous print job.
            // NSPaperOrientationPortrait = 0, NSPaperOrientationLandscape = 1.
            let orientation: isize = if landscape { 1 } else { 0 };
            msg_set_int(
                info,
                sel_registerName(c"setOrientation:".as_ptr()),
                orientation,
            );
            msg_set_size(
                info,
                sel_registerName(c"setPaperSize:".as_ptr()),
                NSSize {
                    width: width_pt,
                    height: height_pt,
                },
            );
            // The sheet is sized to the whole paper (CSS @page margin 0); the default margins of
            // NSPrintInfo shrank the page area and pushed every sheet onto a second page.
            let msg_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            for sel in [
                c"setTopMargin:",
                c"setBottomMargin:",
                c"setLeftMargin:",
                c"setRightMargin:",
            ] {
                msg_set_f64(info, sel_registerName(sel.as_ptr()), 0.0);
            }
            Ok(())
        })();
        objc_autoreleasePoolPop(pool);
        result
    }
}

#[tauri::command]
async fn print_window(
    window: tauri::WebviewWindow,
    width_mm: f64,
    height_mm: f64,
    landscape: bool,
) -> Result<(), String> {
    let (width_pt, height_pt) = validate_print_size_mm(width_mm, height_mm)?;
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        let w = window.clone();
        window
            .run_on_main_thread(move || {
                let res = configure_shared_print_info(width_pt, height_pt, landscape)
                    .and_then(|()| w.print().map_err(|e| e.to_string()));
                let _ = tx.send(res);
            })
            .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || {
            rx.recv()
                .map_err(|_| t("印刷処理の結果を受け取れませんでした").to_string())?
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (width_pt, height_pt, landscape);
        window.print().map_err(|e| e.to_string())
    }
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
/// 300 DPI expressed in pixels per metre: round(300 / 0.0254) = 11811.
const PNG_300DPI_PPM: u32 = 11_811;

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

type PngChunk<'a> = (&'a [u8; 4], &'a [u8]);

/// Validates PNG signature and chunk structure, returning `(chunk_type, raw_chunk_slice)` entries.
fn parse_png_chunks(png: &[u8]) -> Result<Vec<PngChunk<'_>>, String> {
    if png.len() < 8 || png[..8] != PNG_SIGNATURE {
        return Err(t("画像を作成できませんでした").into());
    }
    let mut pos = 8usize;
    let mut chunks: Vec<(&[u8; 4], &[u8])> = Vec::new();
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as usize;
        let end = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or_else(|| t("画像を作成できませんでした").to_string())?;
        if end > png.len() {
            return Err(t("画像を作成できませんでした").into());
        }
        let kind: &[u8; 4] = png[pos + 4..pos + 8].try_into().unwrap();
        chunks.push((kind, &png[pos..end]));
        pos = end;
        if kind == b"IEND" {
            break;
        }
    }
    if chunks.first().map(|(k, _)| *k) != Some(b"IHDR") {
        return Err(t("画像を作成できませんでした").into());
    }
    Ok(chunks)
}

/// Inserts (or replaces) a PNG `pHYs` chunk right after `IHDR` with the given pixels-per-metre.
fn inject_png_phys(png: &[u8], ppm: u32) -> Result<Vec<u8>, String> {
    let chunks = parse_png_chunks(png)?;

    let mut phys_body = [0u8; 13];
    phys_body[0..4].copy_from_slice(b"pHYs");
    phys_body[4..8].copy_from_slice(&ppm.to_be_bytes());
    phys_body[8..12].copy_from_slice(&ppm.to_be_bytes());
    phys_body[12] = 1; // unit = metre
    let phys_crc = crc32_ieee(&phys_body);

    let mut out = Vec::with_capacity(png.len() + 21);
    out.extend_from_slice(&PNG_SIGNATURE);
    out.extend_from_slice(chunks[0].1); // IHDR
    out.extend_from_slice(&9u32.to_be_bytes());
    out.extend_from_slice(&phys_body);
    out.extend_from_slice(&phys_crc.to_be_bytes());
    for (kind, raw) in &chunks[1..] {
        if *kind == b"pHYs" {
            continue;
        }
        out.extend_from_slice(raw);
    }
    Ok(out)
}

/// Prepares decoded PNG bytes for saving: always validates the PNG header/chunks,
/// and embeds the 300dpi `pHYs` chunk only when `embed_phys` is true.
fn prepare_export_png(png: Vec<u8>, embed_phys: bool) -> Result<Vec<u8>, String> {
    if embed_phys {
        inject_png_phys(&png, PNG_300DPI_PPM)
    } else {
        parse_png_chunks(&png)?;
        Ok(png)
    }
}

fn is_windows_reserved_stem(stem: &str) -> bool {
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// The save dialog has asked about `picked` only: a name it was tidied into ("a..png" → "a.png")
/// may be another file.
fn needs_overwrite_check(picked: &std::path::Path, target: &std::path::Path, single: bool) -> bool {
    !(single && target == picked) && target.exists()
}

fn sanitize_png_filename(raw: &str) -> Result<String, String> {
    let stripped = raw
        .strip_suffix(".png")
        .or_else(|| raw.strip_suffix(".PNG"))
        .unwrap_or(raw);
    let mut stem = String::with_capacity(stripped.len());
    for ch in stripped.chars() {
        if ch.is_control() {
            continue;
        }
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            stem.push('_');
        } else {
            stem.push(ch);
        }
    }
    let stem = stem
        .trim()
        .trim_matches(|c: char| c == '.' || c.is_whitespace());
    if stem.is_empty() {
        return Err(t("ファイル名が空です").into());
    }
    let safe_stem = if is_windows_reserved_stem(stem) {
        format!("_{stem}")
    } else {
        stem.to_string()
    };
    Ok(format!("{safe_stem}.png"))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportPngFile {
    filename: String,
    png_base64: String,
    embed_phys: bool,
}

fn run_export_cheatsheet_pngs(
    app: &tauri::AppHandle,
    files: Vec<ExportPngFile>,
    name_prefix: &str,
    dialog_title: Option<&str>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    if files.is_empty() {
        return Err(t("保存する画像がありません").into());
    }
    if files.len() > 32 {
        return Err(t("保存する画像の数が多すぎます").into());
    }

    let mut prepared: Vec<(String, Vec<u8>)> = Vec::with_capacity(files.len());
    let mut seen_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for f in files {
        let name = sanitize_png_filename(&f.filename)?;
        if !seen_names.insert(name.to_ascii_lowercase()) {
            return Err(tf!("保存するファイル名が重複しています: {name}"; name = name));
        }
        let decoded = icons::base64_decode(&f.png_base64)?;
        let prepared_bytes = prepare_export_png(decoded, f.embed_phys)?;
        prepared.push((name, prepared_bytes));
    }

    // A save dialog with an editable name, like any other app. One image is saved under exactly that
    // name; several (one per device) replace the profile part of their names with it.
    let single = prepared.len() == 1;
    let default_name = if single {
        prepared[0].0.clone()
    } else {
        format!("{name_prefix}.png")
    };
    let Some(picked) = app
        .dialog()
        .file()
        .set_title(dialog_title.unwrap_or(t("チートシート画像を保存")))
        .set_file_name(&default_name)
        .add_filter("PNG", &["png"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let dest = picked.into_path().map_err(|e| e.to_string())?;
    let folder = dest
        .parent()
        .ok_or(t("保存先のフォルダが分かりません"))?
        .to_path_buf();
    let typed_stem = dest
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(t("ファイル名が読めません"))?
        .to_string();
    let prepared: Vec<(String, Vec<u8>)> = prepared
        .into_iter()
        .map(|(name, bytes)| {
            let renamed = if single {
                format!("{typed_stem}.png")
            } else {
                match name.strip_prefix(name_prefix) {
                    Some(rest) => format!("{typed_stem}{rest}"),
                    None => format!("{typed_stem}_{name}"),
                }
            };
            sanitize_png_filename(&renamed).map(|n| (n, bytes))
        })
        .collect::<Result<_, _>>()?;

    let existing: Vec<&str> = prepared
        .iter()
        .filter(|(name, _)| needs_overwrite_check(&dest, &folder.join(name), single))
        .map(|(name, _)| name.as_str())
        .collect();
    if !existing.is_empty() {
        let msg = tf!(
            "保存先フォルダに同名のファイルがすでにあります。\n上書きしますか？\n\n{}",
            existing.join("\n")
        );
        let confirmed = app
            .dialog()
            .message(msg)
            .title(t("上書きの確認"))
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                t("上書きする").into(),
                t("キャンセル").into(),
            ))
            .blocking_show();
        if !confirmed {
            return Ok(None);
        }
    }

    for (name, bytes) in &prepared {
        let dst = folder.join(name);
        std::fs::write(&dst, bytes)
            .map_err(|e| tf!("{}を保存できませんでした: {e}", name; e = e))?;
    }
    Ok(Some(folder.display().to_string()))
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct IconImageResult {
    id: String,
    data_url: String,
}

#[tauri::command]
async fn get_icon_images(
    shared: State<'_, Arc<Shared>>,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let dir = shared_icons_dir(&shared);
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = std::collections::BTreeMap::new();
        for id in ids {
            if let Some(url) = icons::load_icon_data_url(&dir, &id) {
                out.insert(id, url);
            }
        }
        out
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn save_app_icon_image(
    shared: State<'_, Arc<Shared>>,
    target: String,
) -> Result<IconImageResult, String> {
    let dir = shared_icons_dir(&shared);
    tauri::async_runtime::spawn_blocking(move || {
        let raw = menus::app_icon_png_256(&target)?;
        let (id, png) = icons::normalize_app_icon_png(&raw)?;
        icons::save_icon_png(&dir, &id, &png)?;
        Ok(IconImageResult {
            id,
            data_url: format!("data:image/png;base64,{}", icons::base64_encode(&png)),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_icon_image_file(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<Option<IconImageResult>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dir = shared_icons_dir(&shared);
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title(t("ボタンの画像を選択"))
            .add_filter(t("画像 (PNG / JPEG)"), &["png", "jpg", "jpeg"])
            .blocking_pick_file()
            .and_then(|p| p.into_path().ok());
        let Some(src) = picked else {
            return Ok(None);
        };
        let raw = icons::read_picked_image(&src)?;
        let (id, png) = icons::normalize_icon_png(&raw)?;
        icons::save_icon_png(&dir, &id, &png)?;
        Ok(Some(IconImageResult {
            id,
            data_url: format!("data:image/png;base64,{}", icons::base64_encode(&png)),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_app_icon_image(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<Option<IconImageResult>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dir = shared_icons_dir(&shared);
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file().set_title(t("アプリケーションを選択"));
        if cfg!(target_os = "macos") {
            dialog = dialog
                .set_directory("/Applications")
                .add_filter(t("アプリケーション"), &["app"]);
        } else if cfg!(target_os = "windows") {
            dialog = dialog
                .set_directory(r"C:\Program Files")
                .add_filter(t("アプリケーション (.exe)"), &["exe"]);
        }
        let picked = dialog.blocking_pick_file().and_then(|p| p.into_path().ok());
        let Some(src) = picked else {
            return Ok(None);
        };
        let path_str = src
            .to_str()
            .ok_or_else(|| t("アプリケーションのパスが正しくありません").to_string())?;
        let raw = menus::app_icon_png_256(path_str)?;
        let (id, png) = icons::normalize_app_icon_png(&raw)?;
        icons::save_icon_png(&dir, &id, &png)?;
        Ok(Some(IconImageResult {
            id,
            data_url: format!("data:image/png;base64,{}", icons::base64_encode(&png)),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_cheatsheet_pngs(
    app: tauri::AppHandle,
    files: Vec<ExportPngFile>,
    name_prefix: String,
    dialog_title: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_export_cheatsheet_pngs(&app, files, &name_prefix, dialog_title.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lists running foreground applications (excluding Patty itself) for the menu picker.
/// State of the floating picture; null where it is not supported.
#[tauri::command]
fn float_state() -> Option<float::View> {
    float::view()
}

#[tauri::command]
fn set_float_device(device: String, on: bool, profile: Option<String>) -> Result<(), String> {
    float::set_device(&device, on, profile)
}

/// The main window is in front with this profile open.
#[tauri::command]
fn show_open_profile(shared: State<'_, Arc<Shared>>, profile: String) -> Result<(), String> {
    shared.set_open_profile(profile.clone());
    lcd::front_changed();
    float::show_open_profile(profile)
}

#[tauri::command]
fn set_float_devices(devices: Vec<float::Device>, profiles: Vec<String>) -> Result<(), String> {
    float::set_devices(devices, profiles)
}

#[tauri::command]
async fn set_float_image(
    device: String,
    profile: String,
    png_base64: String,
    hits: Vec<float::Hit>,
    screen: Option<float::Area>,
    drawn_as: Option<String>,
) -> Result<(), String> {
    float::set_image(
        device,
        profile,
        icons::base64_decode(&png_base64)?,
        hits,
        screen,
        drawn_as,
    )
}

/// Songs of the Apple Music library matching `query`.
#[tauri::command]
async fn search_music(query: String) -> Result<Vec<music::Song>, String> {
    tauri::async_runtime::spawn_blocking(move || music::search(&query))
        .await
        .map_err(|e| e.to_string())?
}

/// The song playing (or paused) in the given service.
#[tauri::command]
async fn current_music(service: config::MusicService) -> Result<music::Song, String> {
    tauri::async_runtime::spawn_blocking(move || music::current(service))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn running_apps() -> Result<Vec<menus::AppInfo>, String> {
    tauri::async_runtime::spawn_blocking(menus::running_apps)
        .await
        .map_err(|e| e.to_string())?
}

/// Reads the menu bar tree of a running application by its process ID.
#[tauri::command]
async fn app_menus(pid: i32) -> Result<Vec<menus::MenuNode>, String> {
    tauri::async_runtime::spawn_blocking(move || menus::app_menus(pid))
        .await
        .map_err(|e| e.to_string())?
}

/// Returns a 32x32 PNG data URL for an application's official icon.
#[tauri::command]
async fn app_icon(name: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || menus::app_icon(&name))
        .await
        .ok()
        .flatten()
}

/// 「使い方」 in the settings: the same page as in the menus.
#[tauri::command]
fn open_help() -> Result<(), String> {
    sender::open_url(help_url(i18n::is_japanese()))
}

/// Opens the same panel as the About item of the app menu.
#[tauri::command]
fn show_about(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        app.run_on_main_thread(|| {
            use objc2_app_kit::{
                NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion,
                NSApplication,
            };
            use objc2_foundation::{MainThreadMarker, NSDictionary, NSString, ns_string};

            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let keys = unsafe {
                [
                    NSAboutPanelOptionApplicationName,
                    NSAboutPanelOptionApplicationVersion,
                    ns_string!("Copyright"),
                ]
            };
            let values = ["Patty", env!("CARGO_PKG_VERSION"), t(COPYRIGHT)]
                .map(|s| NSString::from_str(s).into_super().into_super());
            let options = NSDictionary::from_retained_objects(&keys, &values);
            unsafe {
                NSApplication::sharedApplication(mtm)
                    .orderFrontStandardAboutPanelWithOptions(&options);
            }
        })
        .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
        let mut dialog = app
            .dialog()
            .message(format!(
                "Patty v{}\n{}",
                env!("CARGO_PKG_VERSION"),
                t(COPYRIGHT)
            ))
            .title(t("Pattyについて"))
            .kind(MessageDialogKind::Info);
        if let Some(main) = app.get_webview_window("main") {
            dialog = dialog.parent(&main);
        }
        dialog.show(|_| {});
        Ok(())
    }
}

fn build_about_item<R: tauri::Runtime>(
    handle: &tauri::AppHandle<R>,
) -> tauri::Result<PredefinedMenuItem<R>> {
    PredefinedMenuItem::about(
        handle,
        Some(t("Pattyについて")),
        Some(tauri::menu::AboutMetadata {
            name: Some("Patty".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            copyright: Some(t(COPYRIGHT).into()),
            authors: Some(vec!["smememe".into()]),
            license: Some("PolyForm Shield 1.0.0".into()),
            website: Some(help_url(i18n::is_japanese()).into()),
            ..Default::default()
        }),
    )
}

fn build_menu<R: tauri::Runtime>(handle: &tauri::AppHandle<R>) -> tauri::Result<Menu<R>> {
    #[cfg(not(target_os = "macos"))]
    {
        let quit_item = MenuItem::with_id(handle, MENU_QUIT, t("終了"), true, None::<&str>)?;
        let file_menu = Submenu::with_items(handle, t("ファイル"), true, &[&quit_item])?;
        let help_item =
            MenuItem::with_id(handle, MENU_HELP, t("Pattyの使い方"), true, None::<&str>)?;
        let report_item = MenuItem::with_id(
            handle,
            MENU_REPORT_BUG,
            t("不具合の報告・ご意見…"),
            true,
            None::<&str>,
        )?;
        let about_item = build_about_item(handle)?;
        let help_menu = Submenu::with_items(
            handle,
            t("ヘルプ"),
            true,
            &[
                &help_item,
                &report_item,
                &PredefinedMenuItem::separator(handle)?,
                &about_item,
            ],
        )?;
        Menu::with_items(handle, &[&file_menu, &help_menu])
    }

    #[cfg(target_os = "macos")]
    {
        let menu = Menu::default(handle)?;
        attach_about_and_help(handle, &menu)?;
        // AppKit's performClose: requires a closable title bar. Route the same menu
        // action through Tauri so it also reaches the borderless WIP window.
        let close_label = PredefinedMenuItem::close_window(handle, None)?.text()?;
        let close_item =
            MenuItem::with_id(handle, MENU_CLOSE_WINDOW, &close_label, true, Some("Cmd+W"))?;
        // If a File submenu already exists in the default menu, prepend our items to it; otherwise insert a "ファイル" submenu.
        let mut attached = false;
        for item in menu.items()? {
            if let tauri::menu::MenuItemKind::Submenu(sub) = item {
                if sub.id().0 == tauri::menu::WINDOW_SUBMENU_ID {
                    let close_index = sub.items()?.len() - 1;
                    sub.remove_at(close_index)?;
                    let close_item = MenuItem::with_id(
                        handle,
                        MENU_CLOSE_WINDOW,
                        &close_label,
                        true,
                        None::<&str>,
                    )?;
                    sub.append(&close_item)?;
                }
                let text = sub.text().unwrap_or_default();
                if text == "File" || text == t("ファイル") {
                    let _ = sub.set_text(t("ファイル"));
                    sub.remove_at(0)?;
                    sub.insert(&close_item, 0)?;
                    attached = true;
                }
            }
        }
        if !attached {
            let file_menu = Submenu::with_items(handle, t("ファイル"), true, &[&close_item])?;
            menu.insert(&file_menu, 1)?;
        }
        Ok(menu)
    }
}

/// Replaces the default About item (to show the copyright) and fills the Help menu on macOS.
#[cfg(target_os = "macos")]
fn attach_about_and_help<R: tauri::Runtime>(
    handle: &tauri::AppHandle<R>,
    menu: &Menu<R>,
) -> tauri::Result<()> {
    let about = build_about_item(handle)?;
    let help_item = MenuItem::with_id(handle, MENU_HELP, t("Pattyの使い方"), true, None::<&str>)?;
    let report_item = MenuItem::with_id(
        handle,
        MENU_REPORT_BUG,
        t("不具合の報告・ご意見…"),
        true,
        None::<&str>,
    )?;
    let mut help_menu = None;
    for (i, item) in menu.items()?.into_iter().enumerate() {
        let tauri::menu::MenuItemKind::Submenu(sub) = item else {
            continue;
        };
        let text = sub.text().unwrap_or_default();
        // On macOS the first submenu is the app menu: replace the first item (About) and the last
        // item (Quit, so ⌘Q / app menu Quit goes through quit::request instead of NSApplication terminate:).
        if i == 0 {
            let items = sub.items()?;
            if !items.is_empty() {
                sub.remove_at(0)?;
            }
            sub.insert(&about, 0)?;
            let items = sub.items()?;
            if let Some(last) = items.last() {
                let quit_label = match last {
                    tauri::menu::MenuItemKind::Predefined(p) => p.text().ok(),
                    tauri::menu::MenuItemKind::MenuItem(m) => m.text().ok(),
                    _ => None,
                }
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| t("Pattyを終了").to_string());
                sub.remove_at(items.len() - 1)?;
                let quit_item =
                    MenuItem::with_id(handle, MENU_QUIT, quit_label, true, Some("CmdOrCtrl+Q"))?;
                sub.append(&quit_item)?;
            }
        }
        if text == "Help" || text == t("ヘルプ") {
            help_menu = Some(sub);
        }
    }
    let help_menu = match help_menu {
        Some(sub) => sub,
        None => {
            let sub = Submenu::new(handle, t("ヘルプ"), true)?;
            menu.append(&sub)?;
            sub
        }
    };
    help_menu.set_text(t("ヘルプ"))?;
    help_menu.append(&help_item)?;
    help_menu.append(&report_item)?;
    Ok(())
}

const DIAG_LOG_MAX_BYTES: usize = 64 * 1024;

static DIAG_LOG_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn init_diag_log(path: std::path::PathBuf) {
    let _ = DIAG_LOG_PATH.set(path);
    diag_log("startup");
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".into());
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("(non-string panic)");
        diag_log(&format!("panic at {loc}: {msg}"));
        prev(info);
    }));
}

pub(crate) fn diag_log(event: &str) {
    if let Some(path) = DIAG_LOG_PATH.get() {
        append_diag_log(path, event, DIAG_LOG_MAX_BYTES);
    }
}

/// How long the page may take to draw for the first time before it is loaded again.
const PAGE_READY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// How far the page has come at startup, in order. Same names as `reportPageStep` in main.js.
const PAGE_STEPS: [&str; 5] = ["nothing", "script", "layouts", "config", "drawn"];

static PAGE_GENERATION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PAGE_STEP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The page calls this as it starts up, and with "drawn" once its first screen
/// (or an error in its place) is there.
#[tauri::command]
fn page_step(step: &str) {
    if let Some(i) = PAGE_STEPS.iter().position(|s| *s == step) {
        PAGE_STEP.store(i, std::sync::atomic::Ordering::SeqCst);
    }
}

fn current_page_step() -> &'static str {
    let i = PAGE_STEP.load(std::sync::atomic::Ordering::SeqCst);
    PAGE_STEPS.get(i).copied().unwrap_or(PAGE_STEPS[0])
}

fn page_drawn() -> bool {
    current_page_step() == "drawn"
}

/// Writes down how the window stood when its page failed to draw.
fn log_window_state(w: &tauri::WebviewWindow) {
    let window = w.clone();
    let queued = w.run_on_main_thread(move || {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        #[cfg(target_os = "macos")]
        let occluded = window.ns_window().ok().and_then(|ptr| {
            use objc2_app_kit::{NSWindow, NSWindowOcclusionState};
            unsafe { ptr.cast::<NSWindow>().as_ref() }.map(|ns| {
                !ns.occlusionState()
                    .contains(NSWindowOcclusionState::Visible)
            })
        });
        #[cfg(not(target_os = "macos"))]
        let occluded: Option<bool> = None;
        diag_log(&format!(
            "window_state visible={visible} focused={focused} occluded={}",
            occluded.map_or("unknown".to_string(), |o| o.to_string())
        ));
    });
    if let Err(e) = queued {
        diag_log(&format!("window_state_unknown: {e}"));
    }
}

/// WebKit has been seen to fetch the whole page at startup and then never run it, which leaves
/// the window blank. Loads the page again, once, when it has not drawn itself in time.
fn watch_page_start(app: &tauri::AppHandle) {
    let generation = PAGE_GENERATION.load(Ordering::SeqCst);
    let handle = app.clone();
    std::thread::spawn(move || {
        let stale = || PAGE_GENERATION.load(Ordering::SeqCst) != generation;
        std::thread::sleep(PAGE_READY_TIMEOUT);
        if stale() || page_drawn() {
            return;
        }
        diag_log(&format!(
            "page_not_ready step={}: reloading",
            current_page_step()
        ));
        let Some(w) = handle.get_webview_window("main") else {
            diag_log("page_reload_skipped: no window");
            return;
        };
        log_window_state(&w);
        PAGE_STEP.store(0, Ordering::SeqCst);
        if let Err(e) = restart_page(&w) {
            diag_log(&format!("page_reload_failed: {e}"));
            return;
        }
        // A page that stopped before it was committed has no address to load again.
        // Under `tauri dev` the page is on the dev server, not at this address.
        #[cfg(target_os = "macos")]
        {
            std::thread::sleep(std::time::Duration::from_secs(3));
            if !stale()
                && !tauri::is_dev()
                && !page_drawn()
                && let Ok(url) = tauri::Url::parse("tauri://localhost")
                && let Err(e) = w.navigate(url)
            {
                diag_log(&format!("page_open_failed: {e}"));
            }
        }
        std::thread::sleep(PAGE_READY_TIMEOUT);
        if stale() {
            return;
        }
        if page_drawn() {
            diag_log("page_ready_after_reload");
        } else {
            diag_log(&format!(
                "page_still_not_ready step={}",
                current_page_step()
            ));
        }
    });
}

/// A stuck page process does not answer a plain reload. On macOS end it instead:
/// Tauri loads the page again in a new process when the old one is gone.
#[cfg(target_os = "macos")]
fn restart_page(w: &tauri::WebviewWindow) -> tauri::Result<()> {
    let window = w.clone();
    w.with_webview(move |view| {
        use objc2::{msg_send, runtime::AnyObject, sel};
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        const SIGKILL: i32 = 9;
        let ended = unsafe { view.inner().cast::<AnyObject>().as_ref() }.is_some_and(|view| {
            // Not public API, so check that this macOS has it.
            let known: bool =
                unsafe { msg_send![view, respondsToSelector: sel!(_webProcessIdentifier)] };
            let pid: i32 = if known {
                unsafe { msg_send![view, _webProcessIdentifier] }
            } else {
                0
            };
            pid > 1 && unsafe { kill(pid, SIGKILL) } == 0
        });
        if !ended && let Err(e) = window.reload() {
            diag_log(&format!("page_reload_failed: {e}"));
        }
    })
}

#[cfg(not(target_os = "macos"))]
fn restart_page(w: &tauri::WebviewWindow) -> tauri::Result<()> {
    w.reload()
}

/// Appends one timestamped lifecycle line to a size-bounded diagnostic log file.
/// Never logs user input, keystrokes, or configuration secrets.
fn append_diag_log(path: &std::path::Path, event: &str, max_bytes: usize) {
    use std::io::Write;
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    let _guard = LOCK
        .get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let clean = event.replace(['\r', '\n'], " ");
    let entry = format!("[{secs}] {clean}\n");

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let existing = std::fs::read(path).unwrap_or_default();
    if existing.len() + entry.len() > max_bytes && max_bytes > entry.len() {
        // Keep the newest half of the log (aligned to a line boundary).
        let keep_target = max_bytes / 2;
        let start = existing.len().saturating_sub(keep_target);
        let cut = existing[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map(|i| start + i + 1)
            .unwrap_or(existing.len());
        let mut trimmed = Vec::with_capacity(existing.len() - cut + entry.len());
        trimmed.extend_from_slice(&existing[cut..]);
        trimmed.extend_from_slice(entry.as_bytes());
        let _ = std::fs::write(path, trimmed);
    } else if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(entry.as_bytes());
    }
}

/// Returns a clamped `(x, y)` position if the window's title bar / body has drifted off-screen
/// (for example after unplugging a display or changing DPI scale while hidden); returns `None`
/// when the window is already comfortably reachable inside the work area.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn clamp_window_position(
    pos: (i32, i32),
    size: (u32, u32),
    work_pos: (i32, i32),
    work_size: (u32, u32),
) -> Option<(i32, i32)> {
    const MIN_VISIBLE_X: i32 = 80;
    const MIN_VISIBLE_Y: i32 = 40;

    let (x, y) = pos;
    let w = size.0 as i32;
    let h = size.1 as i32;
    let (wx, wy) = work_pos;
    let ww = work_size.0 as i32;
    let wh = work_size.1 as i32;
    if ww <= 0 || wh <= 0 || w <= 0 || h <= 0 {
        return None;
    }

    let title_above_top = y < wy;
    let title_below_bottom = y > wy + wh - MIN_VISIBLE_Y;
    let off_left = x + w < wx + MIN_VISIBLE_X;
    let off_right = x > wx + ww - MIN_VISIBLE_X;
    if !title_above_top && !title_below_bottom && !off_left && !off_right {
        return None;
    }

    let max_x = wx + (ww - w).max(0);
    let max_y = wy + (wh - h).max(0);
    let new_x = x.clamp(wx, max_x);
    let new_y = y.clamp(wy, max_y);
    if (new_x, new_y) == (x, y) {
        None
    } else {
        Some((new_x, new_y))
    }
}

#[cfg(target_os = "windows")]
fn ensure_window_on_screen(w: &tauri::WebviewWindow) {
    let Ok(pos) = w.outer_position() else {
        return;
    };
    let Ok(size) = w.outer_size() else {
        return;
    };
    let monitor = w
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let area = monitor.work_area();
    if let Some((nx, ny)) = clamp_window_position(
        (pos.x, pos.y),
        (size.width, size.height),
        (area.position.x, area.position.y),
        (area.size.width, area.size.height),
    ) {
        diag_log(&format!(
            "clamp_window ({},{}) -> ({nx},{ny}) size={}x{} work=({},{}) {}x{}",
            pos.x,
            pos.y,
            size.width,
            size.height,
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height
        ));
        let _ = w.set_position(tauri::PhysicalPosition::new(nx, ny));
    }
}

const RECREATE_MAX_CONSECUTIVE_FAILURES: u32 = 3;
const RECREATE_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);
/// After the failures run out, how long until opening the window is tried again (a passing
/// trouble such as a WebView2 update must not lose the window until Patty restarts).
const RECREATE_LOCKOUT: std::time::Duration = std::time::Duration::from_secs(60);

struct RecreateLimiter {
    in_progress: bool,
    consecutive_failures: u32,
    last_failure: Option<std::time::Instant>,
}

impl RecreateLimiter {
    fn new() -> Self {
        Self {
            in_progress: false,
            consecutive_failures: 0,
            last_failure: None,
        }
    }

    fn try_begin(&mut self, now: std::time::Instant) -> bool {
        if self.in_progress {
            return false;
        }
        let wait = if self.consecutive_failures >= RECREATE_MAX_CONSECUTIVE_FAILURES {
            RECREATE_LOCKOUT
        } else {
            RECREATE_COOLDOWN
        };
        if let Some(last) = self.last_failure
            && now.saturating_duration_since(last) < wait
        {
            return false;
        }
        self.in_progress = true;
        true
    }

    fn finish_success(&mut self) {
        self.in_progress = false;
        self.consecutive_failures = 0;
        self.last_failure = None;
    }

    fn finish_failure(&mut self, now: std::time::Instant) {
        self.in_progress = false;
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.last_failure = Some(now);
    }
}

fn recreate_limiter() -> &'static std::sync::Mutex<RecreateLimiter> {
    static LIMITER: std::sync::OnceLock<std::sync::Mutex<RecreateLimiter>> =
        std::sync::OnceLock::new();
    LIMITER.get_or_init(|| std::sync::Mutex::new(RecreateLimiter::new()))
}

const DEFAULT_WINDOW_WIDTH: f64 = 1280.0;
const DEFAULT_WINDOW_HEIGHT: f64 = 800.0;

/// Returns a smaller logical inner size only when the default `1280x800` window plus its OS frame
/// would exceed the monitor's logical work area (e.g. 1920x1080 at 150% Windows scaling).
/// Returns `None` when the default size fits cleanly.
fn fit_window_size_to_work_area(
    desired: (f64, f64),
    work_area_logical: (f64, f64),
    frame_overhead: (f64, f64),
) -> Option<(f64, f64)> {
    let max_w = (work_area_logical.0 - frame_overhead.0).max(320.0);
    let max_h = (work_area_logical.1 - frame_overhead.1).max(320.0);
    let w = desired.0.min(max_w).floor();
    let h = desired.1.min(max_h).floor();
    if w < desired.0 - 0.5 || h < desired.1 - 0.5 {
        Some((w, h))
    } else {
        None
    }
}

fn fit_window_to_monitor(w: &tauri::WebviewWindow) {
    let monitor = w
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let scale = monitor.scale_factor().max(1.0);
    let wa = monitor.work_area();
    let wa_logical = (wa.size.width as f64 / scale, wa.size.height as f64 / scale);
    let frame_overhead = match (w.outer_size(), w.inner_size()) {
        (Ok(outer), Ok(inner)) => (
            outer.width.saturating_sub(inner.width) as f64 / scale,
            outer.height.saturating_sub(inner.height) as f64 / scale,
        ),
        _ => (0.0, 0.0),
    };
    // Shrink to fit, or grow back to the default once there is room again (e.g. moved to a bigger monitor).
    let (nw, nh) = fit_window_size_to_work_area(
        (DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT),
        wa_logical,
        frame_overhead,
    )
    .unwrap_or((DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT));
    let current = w
        .inner_size()
        .ok()
        .map(|s| (s.width as f64 / scale, s.height as f64 / scale));
    if needs_resize(current, (nw, nh)) {
        let _ = w.set_size(tauri::LogicalSize::new(nw, nh));
    }
}

/// True when the window's logical inner size differs from `target` (or is unknown).
fn needs_resize(current: Option<(f64, f64)>, target: (f64, f64)) -> bool {
    match current {
        Some((cw, ch)) => (cw - target.0).abs() > 1.0 || (ch - target.1).abs() > 1.0,
        None => true,
    }
}

fn configure_main_window(w: &tauri::WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        // Light whatever Windows is set to, as the page is.
        let _ = w.set_theme(Some(tauri::Theme::Light));
        let win = w.clone();
        let queued = w.run_on_main_thread(move || match win.hwnd() {
            Ok(hwnd) => win_frame::apply(windows::Win32::Foundation::HWND(hwnd.0)),
            Err(e) => eprintln!("Patty: could not colour the title bar: {e}"),
        });
        if let Err(e) = queued {
            eprintln!("Patty: could not colour the title bar: {e}");
        }
    }
    #[cfg(target_os = "macos")]
    // The window has a fixed size, so macOS would only show a greyed-out zoom button.
    hide_window_buttons(w, &[objc2_app_kit::NSWindowButton::ZoomButton]);
    fit_window_to_monitor(w);
}

#[cfg(target_os = "macos")]
fn hide_window_buttons(
    w: &tauri::WebviewWindow,
    buttons: &'static [objc2_app_kit::NSWindowButton],
) {
    use objc2_app_kit::NSWindow;
    let win = w.clone();
    let queued = w.run_on_main_thread(move || match win.ns_window() {
        Ok(ptr) => {
            // SAFETY: Tauri returns its live NSWindow, held by `win`, and this runs on the main thread.
            let Some(ns) = (unsafe { ptr.cast::<NSWindow>().as_ref() }) else {
                return;
            };
            for button in buttons {
                if let Some(b) = ns.standardWindowButton(*button) {
                    b.setHidden(true);
                }
            }
        }
        Err(e) => eprintln!("ウィンドウのボタンを隠せませんでした: {e}"),
    });
    if let Err(e) = queued {
        eprintln!("ウィンドウのボタンを隠せませんでした: {e}");
    }
}

fn recreate_main_window(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    {
        let mut limiter = recreate_limiter().lock().unwrap_or_else(|p| p.into_inner());
        if !limiter.try_begin(std::time::Instant::now()) {
            return None;
        }
    }
    // A close still waiting for its answer belongs to the window that is
    // gone: its watch must not destroy the new one.
    CLOSE_SETTLED.store(CLOSE_ASKED.load(Ordering::SeqCst), Ordering::SeqCst);

    let cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .or_else(|| app.config().app.windows.first());
    PAGE_GENERATION.fetch_add(1, Ordering::SeqCst);
    PAGE_STEP.store(0, Ordering::SeqCst);
    let built = match cfg {
        Some(c) => tauri::WebviewWindowBuilder::from_config(app, c)
            .and_then(|b| b.initialization_script(i18n::page_script()).build()),
        None => {
            let builder = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .initialization_script(i18n::page_script())
            .title("Patty")
            .inner_size(1280.0, 800.0)
            .resizable(false)
            .maximizable(false)
            .fullscreen(false);
            #[cfg(target_os = "macos")]
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                // Same as trafficLightPosition in tauri.conf.json: the middle of the 24px title bar.
                .traffic_light_position(tauri::LogicalPosition::new(9.0, 14.0))
                .hidden_title(true);
            builder.build()
        }
    };

    match built {
        Ok(w) => {
            #[cfg(not(target_os = "macos"))]
            if let Ok(menu) = build_menu(app) {
                let _ = w.set_menu(menu);
            }
            configure_main_window(&w);
            watch_page_start(app);
            recreate_limiter()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .finish_success();
            #[cfg(target_os = "windows")]
            diag_log("window_recreated");
            Some(w)
        }
        Err(e) => {
            recreate_limiter()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .finish_failure(std::time::Instant::now());
            eprintln!("Patty: failed to recreate main window: {e}");
            #[cfg(target_os = "windows")]
            diag_log(&format!("window_recreate_failed: {e}"));
            None
        }
    }
}

trait MainEvents {
    fn emit_main(&self, event: &str, data: impl serde::Serialize + Clone) -> tauri::Result<()>;
}
impl MainEvents for tauri::AppHandle {
    fn emit_main(&self, event: &str, data: impl serde::Serialize + Clone) -> tauri::Result<()> {
        if self.get_webview_window("main").is_some() {
            self.emit_to("main", event, data)?;
        }
        Ok(())
    }
}

/// Counts close requests; the page's answer (or the watch below) settles the latest one.
static CLOSE_ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CLOSE_SETTLED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// How long a page that has drawn itself gets to save before the window goes all the same.
const CLOSE_ANSWER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
/// The page said it is saving: how much longer it is waited for before the window is dropped.
const CLOSE_SAVING_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// The last close the page said it is saving for (`close_main_saving`).
static CLOSE_SAVING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn destroy_main(window: &tauri::WebviewWindow) -> Result<(), String> {
    let app = window.app_handle().clone();
    app.state::<Arc<Shared>>().set_window_hidden(true)?;
    if let Err(e) = window.destroy() {
        remember_window_hidden(&app, false);
        return Err(e.to_string());
    }
    // A song being tried in the window stops with it (sounds from buttons go on).
    if let Err(e) = sound::preview_sound(None) {
        diag_log(&format!("preview_stop_failed: {e}"));
    }
    #[cfg(target_os = "windows")]
    show_close_hint_once(&app);
    Ok(())
}

/// The close button: the page saves first and then calls `close_main`. A page that never started
/// (the blank window of 12-17) or does not answer in time cannot keep the window from closing.
fn ask_close_main(window: &tauri::WebviewWindow) {
    // A close still being saved for: another press waits on it rather than starting a shorter watch.
    if CLOSE_ASKED.load(Ordering::SeqCst) > CLOSE_SETTLED.load(Ordering::SeqCst) {
        return;
    }
    let ask = CLOSE_ASKED.fetch_add(1, Ordering::SeqCst) + 1;
    if !page_drawn() {
        diag_log("close_without_page");
        CLOSE_SETTLED.store(ask, Ordering::SeqCst);
        if let Err(e) = destroy_main(window) {
            diag_log(&format!("close_failed: {e}"));
        }
        return;
    }
    if let Err(e) = window.app_handle().emit_main("save-before-close", ()) {
        diag_log(&format!("close_ask_failed: {e}"));
    }
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(CLOSE_ANSWER_TIMEOUT);
        if CLOSE_SETTLED.load(Ordering::SeqCst) >= ask {
            return;
        }
        if CLOSE_SAVING.load(Ordering::SeqCst) >= ask {
            // Still saving, not hung: give it longer.
            std::thread::sleep(CLOSE_SAVING_TIMEOUT);
            if CLOSE_SETTLED.load(Ordering::SeqCst) >= ask {
                return;
            }
        }
        let Some(w) = app.get_webview_window("main") else {
            return;
        };
        diag_log("close_without_answer");
        CLOSE_SETTLED.store(ask, Ordering::SeqCst);
        if let Err(e) = destroy_main(&w) {
            diag_log(&format!("close_failed: {e}"));
        }
    });
}

#[tauri::command]
async fn close_main(window: tauri::WebviewWindow) -> Result<(), String> {
    CLOSE_SETTLED.store(CLOSE_ASKED.load(Ordering::SeqCst), Ordering::SeqCst);
    destroy_main(&window)
}

/// The page got the close and is saving: the watch waits longer before dropping the window.
#[tauri::command]
fn close_main_saving() {
    CLOSE_SAVING.store(CLOSE_ASKED.load(Ordering::SeqCst), Ordering::SeqCst);
}

/// The page could not save: the window stays, and the watch does not close it.
#[tauri::command]
fn close_main_refused() {
    CLOSE_SETTLED.store(CLOSE_ASKED.load(Ordering::SeqCst), Ordering::SeqCst);
}

fn show_main_window(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    let win = app
        .get_webview_window("main")
        .or_else(|| recreate_main_window(app));
    let Some(w) = win else {
        diag_log("show_main_failed");
        use tauri_plugin_dialog::DialogExt;
        app.dialog()
            .message(t("少し待ってから、もう一度開いてください"))
            .title(t("画面を開けませんでした"))
            .show(|_| {});
        return;
    };
    fit_window_to_monitor(&w);
    let _ = w.show();
    let _ = w.unminimize();
    #[cfg(target_os = "windows")]
    ensure_window_on_screen(&w);
    let _ = w.set_focus();
    remember_window_hidden(app, false);
}

fn remember_window_hidden(app: &tauri::AppHandle, hidden: bool) {
    if let Some(shared) = app.try_state::<Arc<Shared>>()
        && let Err(e) = shared.set_window_hidden(hidden)
    {
        eprintln!("Patty: could not save the window state: {e}");
    }
}

#[cfg(target_os = "windows")]
const CLOSE_HINT_TEXT: &str = "Pattyはバックグラウンドで動作し続けています。完全に終了するには、システムトレイからPattyのアイコンを右クリックして「Pattyを終了」を選択してください";

/// Windows: on the first window close, tells the user that Patty keeps running in the tray.
#[cfg(target_os = "windows")]
fn show_close_hint_once(app: &tauri::AppHandle) {
    use tauri_plugin_notification::NotificationExt;
    let Some(shared) = app.try_state::<Arc<Shared>>() else {
        return;
    };
    match shared.take_close_hint() {
        Ok(true) => {
            if let Err(e) = app
                .notification()
                .builder()
                .title("Patty")
                .body(t(CLOSE_HINT_TEXT))
                .show()
            {
                eprintln!("Patty: could not show the close notice: {e}");
            }
        }
        Ok(false) => {}
        Err(e) => eprintln!("Patty: could not save the close notice flag: {e}"),
    }
}

fn apply_dock_policy(app: &tauri::AppHandle, show_in_dock: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = if show_in_dock {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, show_in_dock);
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let handle = app.handle();

    let open_item = MenuItem::with_id(handle, TRAY_OPEN, t("Pattyを開く"), true, None::<&str>)?;
    let quit_item = MenuItem::with_id(handle, TRAY_QUIT, t("Pattyを終了"), true, None::<&str>)?;
    // The window's Help menu is out of reach without the Dock icon, so the tray carries it too.
    let help_item = MenuItem::with_id(handle, TRAY_HELP, t("使い方"), true, None::<&str>)?;
    let report_item = MenuItem::with_id(
        handle,
        TRAY_REPORT_BUG,
        t("不具合の報告・ご意見…"),
        true,
        None::<&str>,
    )?;

    #[cfg(target_os = "macos")]
    let tray_menu = {
        // Without the Dock icon the app menu bar is hidden, so Settings (which also opens About) is here too.
        let settings_item =
            MenuItem::with_id(handle, TRAY_SETTINGS, t("設定…"), true, None::<&str>)?;
        Menu::with_items(
            handle,
            &[
                &open_item,
                &settings_item,
                &PredefinedMenuItem::separator(handle)?,
                &help_item,
                &report_item,
                &PredefinedMenuItem::separator(handle)?,
                &quit_item,
            ],
        )?
    };
    #[cfg(target_os = "windows")]
    let tray_menu = {
        let settings_item =
            MenuItem::with_id(handle, TRAY_SETTINGS, t("設定…"), true, None::<&str>)?;
        Menu::with_items(
            handle,
            &[
                &open_item,
                &settings_item,
                &PredefinedMenuItem::separator(handle)?,
                &help_item,
                &report_item,
                &PredefinedMenuItem::separator(handle)?,
                &quit_item,
            ],
        )?
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let tray_menu = {
        Menu::with_items(
            handle,
            &[
                &open_item,
                &PredefinedMenuItem::separator(handle)?,
                &help_item,
                &report_item,
                &PredefinedMenuItem::separator(handle)?,
                &quit_item,
            ],
        )?
    };

    app.manage(TrayFloats {
        menu: tray_menu.clone(),
        shown: Mutex::new(None),
    });
    show_floats_in_tray(handle);
    app.manage(TrayUpdate {
        menu: tray_menu.clone(),
        item: Mutex::new(None),
    });

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&tray_menu)
        .tooltip("Patty")
        .icon_as_template(cfg!(target_os = "macos"))
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_tray_icon_event(|tray, event| {
            if !cfg!(target_os = "macos")
                && let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
            {
                open_main_from_tray(tray.app_handle());
            }
        });
    #[cfg(target_os = "macos")]
    {
        let icon =
            tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template@2x.png"))?;
        builder = builder.icon(icon);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn handle_menu_event(app: &tauri::AppHandle, id: &str) {
    match id {
        #[cfg(target_os = "macos")]
        MENU_CLOSE_WINDOW => {
            if let Some(window) = app
                .webview_windows()
                .into_values()
                .find(|window| window.is_focused().unwrap_or(false))
                && let Err(e) = window.close()
            {
                eprintln!("ウィンドウを閉じられませんでした: {e}");
            }
        }
        id if id.starts_with(TRAY_FLOAT) => {
            toggle_float_from_tray(app, &id[TRAY_FLOAT.len()..]);
        }
        TRAY_OPEN => {
            open_main_from_tray(app);
        }
        TRAY_UPDATE => {
            // Like 「設定…」: the page takes the flag.
            OPEN_UPDATE_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
            show_main_window(app);
            let _ = app.emit_main("open-update", ());
        }
        TRAY_HELP | TRAY_REPORT_BUG => {
            let url = if id == TRAY_HELP {
                help_url(i18n::is_japanese()).to_string()
            } else {
                feedback_url()
            };
            if let Err(e) = sender::open_url(&url) {
                eprintln!("could not open {url}: {e}");
            }
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        TRAY_SETTINGS => {
            // A recreated window may not be listening yet; the page also takes this flag once it starts.
            OPEN_SETTINGS_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
            show_main_window(app);
            let _ = app.emit_main("open-settings", ());
        }
        TRAY_QUIT => {
            quit::request(app);
        }
        MENU_QUIT => {
            quit::request(app);
        }
        MENU_HELP | MENU_REPORT_BUG => {
            let url = if id == MENU_HELP {
                help_url(i18n::is_japanese()).to_string()
            } else {
                feedback_url()
            };
            if let Err(e) = sender::open_url(&url) {
                eprintln!("could not open {url}: {e}");
            }
        }
        _ => {}
    }
}

/// The pointer position, for recording where a mouse action clicks.
#[tauri::command]
fn mouse_position() -> Result<RecordedPoint, String> {
    let (x, y) = sender::mouse_position()?;
    // Between displays, or they could not be listed: nothing is recorded, and what was is kept.
    let (display, x, y) = displays::locate(&displays::all(), x, y)
        .ok_or_else(|| t("カーソル位置を取得できませんでした").to_string())?;
    Ok(RecordedPoint { x, y, display })
}

/// Brings the settings window to the front, once a click position was recorded in another app.
#[tauri::command]
fn show_main(app: tauri::AppHandle) {
    show_main_window(&app);
}

/// Where the pointer is, from the top-left corner of its display (B-03).
#[derive(Clone, serde::Serialize)]
struct RecordedPoint {
    x: f64,
    y: f64,
    display: config::MouseDisplay,
}

/// B-07: what the check at the end of the countdown of "試す" looks at, read now.
fn try_seen(
    app: &tauri::AppHandle,
    check: actions::TryCheck,
    ctx: &actions::RunContext,
) -> Result<actions::TrySeen, String> {
    use actions::{ClickAt, TryCheck, TrySeen};
    Ok(match check {
        TryCheck::Nothing => TrySeen::Nothing,
        TryCheck::Click(at) => {
            let point = match at {
                ClickAt::Point(x, y, display) => {
                    displays::global_point(x, y, display.as_ref(), &displays::all())?
                }
                ClickAt::Cursor => sender::mouse_position()?,
            };
            TrySeen::Click(point, main_window_frame(app)?)
        }
        TryCheck::ProfileApp => {
            let Some(target) = &ctx.try_app else {
                return Err(
                    t("アプリケーションが不明なため実行できませんでした。もう一度プロファイルを選択してください")
                        .into(),
                );
            };
            TrySeen::ProfileAppInFront(menus::is_frontmost_app(target))
        }
        TryCheck::NotPatty => {
            let mut patty_front = false;
            for (label, w) in app.webview_windows() {
                if w.is_focused()
                    .map_err(|e| tf!("{label}のウィンドウの状態を取得できませんでした: {e}"; label = label, e = e))?
                {
                    patty_front = true;
                    break;
                }
            }
            TrySeen::PattyInFront(patty_front)
        }
    })
}

/// The main window's frame in the units of the mouse action, or None while it is not on screen.
/// macOS: the mouse uses global points, so the physical frame is divided by the window's scale.
/// Windows: the mouse uses virtual-screen pixels (the app is per-monitor DPI aware), as the frame does.
fn main_window_frame(app: &tauri::AppHandle) -> Result<Option<actions::Frame>, String> {
    let Some(w) = app.get_webview_window("main") else {
        return Ok(None);
    };
    let read = |e: tauri::Error| tf!("メインウィンドウの位置を取得できませんでした: {e}"; e = e);
    if !w.is_visible().map_err(read)? || w.is_minimized().map_err(read)? {
        return Ok(None);
    }
    let pos = w.outer_position().map_err(read)?;
    let size = w.outer_size().map_err(read)?;
    let scale = if cfg!(target_os = "macos") {
        w.scale_factor().map_err(read)?
    } else {
        1.0
    };
    Ok(Some(actions::Frame::from_physical(
        pos.x,
        pos.y,
        size.width,
        size.height,
        scale,
    )))
}

/// Pauses the song a "試す" started, when the page is clicked anywhere after it (12-21).
#[tauri::command]
async fn pause_music(service: config::MusicService) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || music::pause(service))
        .await
        .map_err(|e| tf!("曲を停止できませんでした: {e}"; e = e))?
}

/// Runs an action once (the "試す" button), after `delay_ms` so the user can switch apps.
#[tauri::command]
async fn try_action(
    app: tauri::AppHandle,
    action: config::Action,
    delay_ms: u64,
    is_common: Option<bool>,
    profile_app: Option<String>,
) -> Result<(), String> {
    config::validate_action(&action, false)?;
    let ctx = actions::RunContext::for_current_os(
        is_common.unwrap_or(false),
        profile_app.filter(|s| !s.trim().is_empty()),
    );
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms.min(10_000)));
        let seen = try_seen(&app, actions::try_check(&action, ctx.is_common), &ctx)?;
        if let Some(why) = actions::try_refusal(seen, ctx.try_app.as_deref()) {
            return Err(why);
        }
        actions::run_with_context(&action, &ctx)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn accessibility(prompt: bool) -> bool {
    if prompt {
        // Open the Accessibility pane directly instead of the system prompt:
        // the system prompt stays on screen after the user grants access in System Settings.
        let trusted = sender::is_trusted();
        #[cfg(target_os = "macos")]
        if !trusted {
            let _ = std::process::Command::new("/usr/bin/open")
                .arg(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                )
                .status();
        }
        trusted
    } else {
        sender::is_trusted()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    i18n::init(&context.config().identifier);
    // Must be the first plugin: a second launch only brings the running Patty's window to the
    // front and exits (two copies would fight over the MIDI ports and send every key twice).
    let builder = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("wip-save", wip::handle_request)
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::State::default())
        .manage(PickedImport::default());
    #[cfg(target_os = "windows")]
    let builder = builder.plugin(tauri_plugin_notification::init());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_autostart::Builder::new().build());
    let app = builder
        .menu(build_menu)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().0.as_str()))
        .manage(tauri::async_runtime::Mutex::new(()))
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                api.prevent_close();
                if let Some(w) = window.app_handle().get_webview_window("main") {
                    ask_close_main(&w);
                }
            }
            WindowEvent::Focused(true) => {
                if let Some(shared) = window.app_handle().try_state::<Arc<Shared>>() {
                    shared.patty_came_to_front();
                }
                if window.label() == "main" {
                    float::raise_with_main(window.clone());
                }
            }
            WindowEvent::Destroyed if window.label() == WIP_WINDOW => {
                emit_wip_state(window.app_handle(), false);
                if let Some(main) = window.app_handle().get_webview_window("main")
                    && main.is_visible().unwrap_or(false)
                    && !main.is_minimized().unwrap_or(false)
                {
                    let _ = main.set_focus();
                }
            }
            #[cfg(target_os = "windows")]
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                new_inner_size,
                ..
            } => {
                diag_log(&format!(
                    "scale_factor_changed scale={scale_factor:.2} size={}x{}",
                    new_inner_size.width, new_inner_size.height
                ));
            }
            WindowEvent::Destroyed if window.label() == "main" => {
                PAGE_GENERATION.fetch_add(1, Ordering::SeqCst);
                diag_log("window_destroyed");
            }
            _ => {}
        })
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .map_err(|e| tf!("設定フォルダが見つかりません: {e}"; e = e))?;
            // On the first start it is not there yet, and most of what is saved in it does not make it.
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!(
                    "Patty: 設定フォルダを作れませんでした ({}): {e}",
                    dir.display()
                );
            }
            init_diag_log(dir.join("patty.log"));
            #[cfg(target_os = "macos")]
            match login::replace_old_agent() {
                Ok(true) => diag_log("login_item replaced the launch agent"),
                Ok(false) => {}
                Err(e) => {
                    eprintln!("Patty: ログイン時の起動を登録し直せませんでした: {e}");
                    diag_log(&format!("login_item failed: {e}"));
                }
            }
            let _ = WIP_APP.set(app.handle().clone());
            #[cfg(target_os = "macos")]
            quit::watch_quit_events(app.handle());
            #[cfg(debug_assertions)]
            if std::env::var_os("PATTY_DEBUG_PRINT").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    if let Some(w) = handle.get_webview_window("main") {
                        let _ = w.eval("window.dispatchEvent(new Event('patty-debug-print'))");
                    }
                });
            }
            #[cfg(debug_assertions)]
            if let Ok(raw) = std::env::var("PATTY_DEBUG_DESTROY_SECS")
                && let Ok(secs) = raw.trim().parse::<u64>()
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(secs));
                    if let Some(w) = handle.get_webview_window("main") {
                        eprintln!("Patty [debug]: destroying main window after {secs}s");
                        let _ = w.destroy();
                    }
                });
            }
            let (rt, problem) = Runtime::load(dir.join("config.json"));
            if let Some(p) = &problem {
                eprintln!("Patty: {p}");
            }
            let initial_show_in_dock = rt.config.show_in_dock;
            let start_hidden = rt.config.window_hidden;
            let sets_strips = rt
                .config
                .master_switch
                .unwrap_or(master::MasterSwitch::FIRST)
                == master::MasterSwitch::Strips;
            let shared = Shared::new(app.handle().clone(), rt);
            app.manage(shared.clone());
            app.manage(LoadProblem(problem));

            float::init(app.handle(), &shared, &dir);
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            memo::init(app.handle(), &dir);
            setup_tray(app)?;
            apply_dock_policy(app.handle(), initial_show_in_dock);
            modtap::start();
            sound::init(&dir);
            start_checks(app.handle().clone());
            #[cfg(target_os = "windows")]
            wait_for_old_browser();
            if !start_hidden {
                show_main_window(app.handle());
            }

            // Before the devices are looked for.
            lcd::init(app.handle(), &dir);
            // Left out by a version whose window could do it, or before settings were read in.
            if !sets_strips && let Err(e) = lcd::show_strips() {
                eprintln!("Patty: {e}");
            }

            #[cfg(target_os = "macos")]
            music::watch(lcd::music_changed);
            let midi_state = Arc::new(midi::MidiState::default());
            app.manage(midi_state.clone());
            let shared_on_disconnect = shared.clone();
            let handler: midi::Handler = Arc::new(move |port, message| match message {
                midi::MidiMessage::NoteOn { channel, note, .. } => shared.on_note(
                    &port.id,
                    &port.name,
                    port.unit.as_deref(),
                    *channel,
                    *note,
                    true,
                ),
                midi::MidiMessage::NoteOff { channel, note, .. } => shared.on_note(
                    &port.id,
                    &port.name,
                    port.unit.as_deref(),
                    *channel,
                    *note,
                    false,
                ),
                midi::MidiMessage::ControlChange {
                    channel: 1,
                    controller: lcd::MASTER_CONTROLLER,
                    value,
                    ..
                } if lcd::is_screen_port(&port.name) && lcd::on_master(&port.id) => {
                    shared.on_master(*value);
                }
                _ => {}
            });
            let on_disconnect: midi::DisconnectHandler = Arc::new(move |gone| {
                shared_on_disconnect.release_ports(gone);
            });
            midi::start(app.handle().clone(), midi_state, handler, on_disconnect);
            Ok(())
        })
        .invoke_handler({
            let handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
                close_wip,
                keep_wip_open,
                show_about,
                open_help,
                wip_state,
                wip::wip_picture_kept,
                lcd_window_open,
                open_lcd,
                close_lcd,
                lcd_view,
                set_lcd_settings,
                lcd_board,
                fm1_firmware,
                led_mode,
                set_led_mode,
                open_firmware_page,
                lcd_preview,
                lcd_preview_images,
                lcd_import_picture,
                pause_music,
                wip_account_name,
                name_wip_account,
                size_wip,
                set_wip_account_name,
                confirm_quit,
                midi_ports,
                get_config,
                set_binding,
                set_bindings,
                set_profiles,
                set_devices,
                decline_device,
                get_app_settings,
                take_open_settings,
                take_open_profile,
                page_step,
                set_autostart,
                set_show_in_dock,
                set_long_press_ms,
                master_turn,
                set_master_switch,
                check_update,
                latest_check,
                update_offered,
                close_main,
                close_main_refused,
                close_main_saving,
                sound::preview_sound,
                sound::sound_volume,
                sound::set_sound_volume,
                open_release_url,
                take_open_update,
                update::start_update,
                update::cancel_update,
                update::install_update,
                accessibility,
                mouse_position,
                show_main,
                try_action,
                pick_path,
                pick_app,
                export_config,
                pick_import_config,
                import_config,
                restart_after_import,
                set_language,
                running_apps,
                app_menus,
                app_icon,
                search_music,
                current_music,
                float_state,
                set_float_device,
                show_open_profile,
                set_float_devices,
                set_float_image,
                get_icon_images,
                save_app_icon_image,
                pick_icon_image_file,
                pick_app_icon_image,
                print_window,
                export_cheatsheet_pngs
            ];
            move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
                let webview = invoke.message.webview();
                if allows_app_command(
                    webview.window().label(),
                    webview.label(),
                    invoke.message.command(),
                ) {
                    handler(invoke)
                } else {
                    invoke
                        .resolver
                        .reject(t("このウィンドウでは実行できません"));
                    true
                }
            }
        })
        .build(context)
        .expect("error while building Patty");

    app.run(|app_handle, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            show_main_window(app_handle);
        }
        RunEvent::ExitRequested { api, code, .. } => {
            #[cfg(target_os = "windows")]
            if code.is_none() {
                diag_log("exit_requested_prevented code=none");
                api.prevent_exit();
                return;
            }
            // macOS: let the page save unsaved titles first.
            #[cfg(not(target_os = "windows"))]
            if code.is_none() && !quit::is_leaving() {
                if app_handle.get_webview_window("main").is_none() {
                    api.prevent_exit();
                    return;
                }
                diag_log("exit_requested_deferred_for_flush");
                api.prevent_exit();
                quit::request(app_handle);
                return;
            }
            diag_log(&format!("exit_requested code={code:?}"));
            if let Some(shared) = app_handle.try_state::<Arc<Shared>>() {
                // Running macros stop too (B-06); the app does not come back from here.
                shared.stop_input();
            }
        }
        RunEvent::Exit => {
            diag_log("exit");
            #[cfg(target_os = "windows")]
            music::stop_watch();
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            memo::flush();
            float::flush();
            // The device would go on showing a time that stands still.
            lcd::go_dark();
            if let Some(shared) = app_handle.try_state::<Arc<Shared>>() {
                shared.release_all_keys();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_opens_in_the_language_of_the_app() {
        assert_eq!(help_url(true), "https://www.smeagol-kob.com/patty/manual/");
        assert_eq!(help_url(false), "https://github.com/smememe/patty#readme");
    }

    #[test]
    fn wip_can_only_invoke_its_own_app_commands() {
        assert!(allows_app_command("main", "main", "try_action"));
        assert!(!allows_app_command("main", "main", "close_wip"));
        assert!(allows_app_command("main", "main", "wip_picture_kept"));
        assert!(allows_app_command("wip", "wip", "close_wip"));
        assert!(allows_app_command("wip", "wip", "wip_account_name"));
        assert!(allows_app_command("wip", "wip", "name_wip_account"));
        assert!(!allows_app_command("main", "main", "name_wip_account"));
        assert!(allows_app_command("wip", "wip", "size_wip"));
        assert!(!allows_app_command("main", "main", "size_wip"));
        assert!(!allows_app_command("main", "main", "wip_account_name"));
        for command in [
            "try_action",
            "get_config",
            "set_binding",
            "set_wip_account_name",
        ] {
            assert!(!allows_app_command("wip", "wip", command));
        }
        assert!(!allows_app_command("wip", "main", "get_config"));
        assert!(!allows_app_command("main", "wip", "close_wip"));
    }

    #[test]
    fn the_screen_window_can_only_invoke_its_own_app_commands() {
        for command in [
            "close_lcd",
            "set_lcd_settings",
            "lcd_view",
            "lcd_preview",
            "lcd_preview_images",
            "lcd_import_picture",
        ] {
            assert!(allows_app_command("lcd", "lcd", command));
            assert!(!allows_app_command("wip", "wip", command));
        }
        assert!(allows_app_command("main", "main", "lcd_view"));
        for command in [
            "close_lcd",
            "set_lcd_settings",
            "lcd_preview",
            "lcd_preview_images",
            "lcd_import_picture",
        ] {
            assert!(!allows_app_command("main", "main", command));
        }
        for command in ["try_action", "get_config", "lcd_board", "close_wip"] {
            assert!(!allows_app_command("lcd", "lcd", command));
        }
    }

    #[test]
    fn writing_a_file_leaves_those_next_to_it_alone() {
        let dir = std::env::temp_dir().join(format!("patty-write-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (dest, other) = (dir.join("export.json"), dir.join("export.json.tmp"));
        std::fs::write(&dest, b"old").unwrap();
        std::fs::write(&other, b"not ours").unwrap();
        write_atomic(&dest, b"new").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        // A folder cannot be replaced by a file.
        std::fs::remove_file(&dest).unwrap();
        std::fs::create_dir(&dest).unwrap();
        assert!(write_atomic(&dest, b"new").is_err());
        assert_eq!(std::fs::read(&other).unwrap(), b"not ours");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn latest_manifest_is_parsed_and_urls_are_restricted() {
        let ok = r#"{"format":"padkey-latest","version":"0.2.0","url":"https://github.com/smememe/patty/releases/latest"}"#;
        let info = parse_latest_manifest(ok, "0.1.0").unwrap();
        assert_eq!(info.latest.as_deref(), Some("v0.2.0"));
        assert!(info.has_update);
        assert_eq!(info.url, "https://github.com/smememe/patty/releases/latest");

        let same =
            parse_latest_manifest(r#"{"format":"padkey-latest","version":"v0.1.0"}"#, "0.1.0")
                .unwrap();
        assert!(!same.has_update);
        assert_eq!(same.url, RELEASES_PAGE_URL);

        let evil = r#"{"format":"padkey-latest","version":"9.0.0","url":"https://evil.example/github.com/smememe/patty"}"#;
        assert_eq!(
            parse_latest_manifest(evil, "0.1.0").unwrap().url,
            RELEASES_PAGE_URL
        );
        assert!(parse_latest_manifest(r#"{"format":"x","version":"1.0.0"}"#, "0.1.0").is_err());

        // 0.1.2 repaired a bad fault; 0.1.3 is an ordinary release after it.
        let critical = |current| {
            let body = r#"{"format":"padkey-latest","version":"0.1.3","criticalBelow":"0.1.2"}"#;
            parse_latest_manifest(body, current).unwrap().critical
        };
        assert!(critical("0.1.1"));
        assert!(!critical("0.1.2"));
        assert!(!critical("0.1.3"));
        let ordinary = r#"{"format":"padkey-latest","version":"0.1.3"}"#;
        assert!(!parse_latest_manifest(ordinary, "0.1.0").unwrap().critical);
        let only = |key: &str| {
            let body = format!(
                r#"{{"format":"padkey-latest","version":"0.3.0","criticalBelow":"0.2.0","platforms":{{"{key}":{{}}}}}}"#
            );
            let info = parse_latest_manifest(&body, "0.1.0").unwrap();
            (info.has_update, info.critical)
        };
        assert_eq!(only("another-computer"), (false, false));
        let os = if cfg!(target_os = "macos") {
            "darwin"
        } else {
            std::env::consts::OS
        };
        let here = format!("{os}-{}", std::env::consts::ARCH);
        assert_eq!(only(&here), (true, true));
        assert_eq!(only(&format!("{here}-nsis")), (true, true));
        assert!(
            parse_latest_manifest(r#"{"format":"padkey-latest","version":"abc"}"#, "0.1.0")
                .is_err()
        );

        assert!(!is_allowed_external_url("https://note.com/someone/n/abc"));
        assert!(is_allowed_external_url(
            "https://github.com/smememe/patty/releases"
        ));
        assert!(is_allowed_external_url("https://github.com/smememe/patty"));
        assert!(!is_allowed_external_url("https://github.com/other/repo"));
        assert!(!is_allowed_external_url(
            "https://github.com/smememe/patty/../../other/repo"
        ));
        assert!(!is_allowed_external_url(
            "https://github.com/smememe/patty/%2e%2e/%2E%2E/other/repo"
        ));
        assert!(!is_allowed_external_url("http://github.com/smememe/patty"));
        assert!(!is_allowed_external_url(
            "https://github.com/smememe/patty-evil/releases"
        ));
        assert!(!is_allowed_external_url(
            "https://github.com.evil.example/smememe/patty"
        ));
        assert!(!is_allowed_external_url(
            "https://user@github.com/smememe/patty"
        ));
        assert!(!is_allowed_external_url("http://github.com/smememe/patty"));
        assert!(!is_allowed_external_url("file:///etc/passwd"));
    }
    use std::fs;

    #[test]
    fn the_feedback_link_tells_the_versions_and_the_language_only() {
        let url = tauri::Url::parse(&feedback_url()).unwrap();
        assert_eq!(url.host_str(), Some("smememe.github.io"));
        let told: Vec<_> = url.query_pairs().into_owned().collect();
        assert_eq!(
            told,
            [
                ("v".into(), env!("CARGO_PKG_VERSION").into()),
                ("os".into(), system_name()),
                ("lang".into(), i18n::current().into())
            ]
        );
        #[cfg(target_os = "macos")]
        assert!(
            system_name()
                .strip_prefix("macOS ")
                .is_some_and(|v| v.split('.').all(|n| n.parse::<u32>().is_ok()))
        );
        assert_eq!(windows_name(10, 26100), "Windows 11 (26100)");
        assert_eq!(windows_name(10, 19045), "Windows 10 (19045)");
    }

    #[test]
    fn parse_imported_rejects_wrong_format_and_version() {
        let mut val = serde_json::to_value(Config::default()).unwrap();
        val["format"] = serde_json::Value::String("other-app".into());
        let err = parse_imported_config(&val.to_string(), "bad.json").unwrap_err();
        assert_eq!(err, "Pattyの設定ファイルではありません");

        let mut val2 = serde_json::to_value(Config::default()).unwrap();
        val2["version"] = serde_json::Value::Number(99.into());
        let err2 = parse_imported_config(&val2.to_string(), "future.json").unwrap_err();
        assert_eq!(
            err2,
            "現在使用中のバージョンでは読み込めない設定ファイルです。Pattyを更新してください"
        );

        let bundle = serde_json::json!({"format": config::PROFILE_FORMAT});
        let err3 = parse_imported_config(&serde_json::to_string(&bundle).unwrap(), "profiles.json")
            .unwrap_err();
        assert_eq!(
            err3,
            "プロファイル単体のファイルは読み込めません。設定全体を書き出したファイルを選択してください"
        );
    }

    #[test]
    fn a_wrong_value_in_a_settings_file_is_blamed_on_the_file() {
        let nothing = std::env::temp_dir().join(format!("patty-no-files-{}", std::process::id()));
        let export = ExportedConfig::capture(&nothing, Config::default(), None).unwrap();
        let mut val = serde_json::to_value(export).unwrap();
        val["longPressMs"] = 9000.into();
        let why = "長押しの判定時間は0.15〜2秒にしてください (9秒)";
        let told = format!("設定ファイルの内容が正しくありません。{why}");
        assert_eq!(
            parse_imported_config(&val.to_string(), "edited.json").unwrap_err(),
            told
        );
        let path = std::env::temp_dir().join(format!("patty-edited-{}.json", std::process::id()));
        std::fs::write(&path, val.to_string()).unwrap();
        assert_eq!(config::load(&path).unwrap_err(), told);
        std::fs::remove_file(&path).ok();
        // The same check on what the screen sends has no file to blame.
        let config: Config = serde_json::from_value(val).unwrap();
        assert_eq!(config.validate().unwrap_err(), why);
    }

    #[test]
    fn replace_config_updates_memory_and_disk() {
        let dir = std::env::temp_dir().join(format!("patty-replace-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let initial = Config::default();
        config::save(&path, &initial).unwrap();

        let (mut rt, problem) = Runtime::load(path.clone());
        assert!(problem.is_none());
        assert_eq!(rt.config, initial);

        let valid_next = Config {
            long_press_ms: 450,
            ..Default::default()
        };
        let released = rt.replace_config(valid_next.clone()).unwrap();
        assert!(released.is_empty());
        assert_eq!(rt.config, valid_next);
        assert_eq!(config::load(&path).unwrap(), valid_next);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_resized_wip_window_moves_only_as_far_as_the_screen_needs() {
        let work = ((0, 25), (1440, 850));
        let at = |pos, size| inside_work_area(pos, size, work.0, work.1);
        assert_eq!(at((300, 40), (538, 800)), (300, 40));
        assert_eq!(at((300, 200), (538, 800)), (300, 75));
        assert_eq!(at((900, 40), (932, 600)), (508, 40));
        assert_eq!(at((-50, 0), (2000, 2000)), (0, 25));
    }

    #[test]
    fn clamp_window_position_keeps_visible_and_rescues_offscreen() {
        let work_pos = (0, 0);
        let work_size = (1920, 1040);
        let win_size = (1280, 800);

        // Comfortably on-screen: leave untouched.
        assert_eq!(
            clamp_window_position((100, 80), win_size, work_pos, work_size),
            None
        );
        // Title bar drifted above top edge: pull back to top of work area.
        assert_eq!(
            clamp_window_position((100, -50), win_size, work_pos, work_size),
            Some((100, 0))
        );
        // Completely off to the right (e.g. unplugged secondary display): pull back inside.
        assert_eq!(
            clamp_window_position((2200, 100), win_size, work_pos, work_size),
            Some((640, 100))
        );
        // Window larger than work area (e.g. 200% scale on 1920x1080): pin top-left to work_pos.
        assert_eq!(
            clamp_window_position((-300, -100), (2560, 1600), work_pos, work_size),
            Some((0, 0))
        );
    }

    #[test]
    fn append_diag_log_trims_when_exceeding_limit() {
        let dir = std::env::temp_dir().join(format!("patty-diaglog-test-{}", std::process::id()));
        let path = dir.join("patty.log");
        let _ = fs::remove_dir_all(&dir);

        for i in 0..30 {
            append_diag_log(&path, &format!("event-{i}"), 256);
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.len() <= 256, "log exceeded max_bytes: {}", text.len());
        assert!(text.contains("event-29"), "newest entry should remain");
        assert!(
            !text.contains("event-0\n"),
            "oldest entry should be trimmed"
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn recreate_limiter_prevents_reentry_and_repeated_failures() {
        let mut lim = RecreateLimiter::new();
        let t0 = std::time::Instant::now();

        // First attempt succeeds to start; concurrent attempt is rejected.
        assert!(lim.try_begin(t0));
        assert!(!lim.try_begin(t0));

        // Failure #1 triggers cooldown.
        lim.finish_failure(t0);
        assert!(!lim.try_begin(t0 + std::time::Duration::from_secs(1)));
        assert!(lim.try_begin(t0 + RECREATE_COOLDOWN));

        // Failure #2 and #3 exhaust consecutive failure budget.
        let t1 = t0 + RECREATE_COOLDOWN;
        lim.finish_failure(t1);
        let t2 = t1 + RECREATE_COOLDOWN;
        assert!(lim.try_begin(t2));
        lim.finish_failure(t2);

        // After reaching max consecutive failures, the cooldown is not enough: it waits the lockout.
        assert!(!lim.try_begin(t2 + RECREATE_COOLDOWN));
        assert!(lim.try_begin(t2 + RECREATE_LOCKOUT));

        // Success resets the counter and cooldown.
        let mut lim2 = RecreateLimiter::new();
        assert!(lim2.try_begin(t0));
        lim2.finish_failure(t0);
        assert!(lim2.try_begin(t1));
        lim2.finish_success();
        assert!(lim2.try_begin(t1));
    }

    #[test]
    fn fit_window_size_to_work_area_shrinks_only_when_needed() {
        // Plenty of room (e.g. 2560x1440): stays 1280x800 (None).
        assert_eq!(
            fit_window_size_to_work_area((1280.0, 800.0), (2560.0, 1400.0), (16.0, 60.0)),
            None
        );
        // 1920x1080 at 150% Windows scaling -> logical work area ~1280x693, frame overhead ~16x60.
        assert_eq!(
            fit_window_size_to_work_area((1280.0, 800.0), (1280.0, 693.0), (16.0, 60.0)),
            Some((1264.0, 633.0))
        );
        // Exact fit with zero frame overhead: stays 1280x800 (None).
        assert_eq!(
            fit_window_size_to_work_area((1280.0, 800.0), (1280.0, 800.0), (0.0, 0.0)),
            None
        );
    }

    #[test]
    fn needs_resize_grows_back_after_shrinking() {
        // Shrunk on a small monitor, now on a big one: grow back to 1280x800.
        assert!(needs_resize(Some((1264.0, 633.0)), (1280.0, 800.0)));
        // Already the default size: leave it.
        assert!(!needs_resize(Some((1280.0, 800.0)), (1280.0, 800.0)));
        // Rounding from the scale factor is ignored.
        assert!(!needs_resize(Some((1279.6, 800.4)), (1280.0, 800.0)));
        // Unknown size: set it.
        assert!(needs_resize(None, (1280.0, 800.0)));
    }

    #[test]
    fn validate_print_size_mm_converts_valid_and_rejects_out_of_range() {
        let (w, h) = validate_print_size_mm(257.0, 182.0).unwrap();
        assert!((w - 728.5039).abs() < 0.01);
        assert!((h - 515.9055).abs() < 0.01);
        assert!(validate_print_size_mm(148.0, 100.0).is_ok());

        assert!(validate_print_size_mm(0.0, 182.0).is_err());
        assert!(validate_print_size_mm(257.0, 10.0).is_err());
        assert!(validate_print_size_mm(2000.0, 182.0).is_err());
        assert!(validate_print_size_mm(f64::NAN, 182.0).is_err());
        assert!(validate_print_size_mm(257.0, f64::INFINITY).is_err());
    }

    #[test]
    fn inject_png_phys_inserts_300dpi_chunk_with_valid_crc() {
        // Minimal valid PNG: signature + 13-byte IHDR + 0-byte IEND.
        let mut png = Vec::new();
        png.extend_from_slice(&PNG_SIGNATURE);
        let mut ihdr = Vec::from(&b"IHDR"[..]);
        ihdr.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&crc32_ieee(&ihdr).to_be_bytes());
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"IEND");
        png.extend_from_slice(&crc32_ieee(b"IEND").to_be_bytes());

        let out = inject_png_phys(&png, PNG_300DPI_PPM).unwrap();
        // Signature (8) + IHDR (4 + 4 + 13 + 4 = 25) => pHYs starts at byte 33.
        let p = 33;
        assert_eq!(u32::from_be_bytes(out[p..p + 4].try_into().unwrap()), 9);
        assert_eq!(&out[p + 4..p + 8], b"pHYs");
        assert_eq!(
            u32::from_be_bytes(out[p + 8..p + 12].try_into().unwrap()),
            11_811
        );
        assert_eq!(
            u32::from_be_bytes(out[p + 12..p + 16].try_into().unwrap()),
            11_811
        );
        assert_eq!(out[p + 16], 1);
        let stored_crc = u32::from_be_bytes(out[p + 17..p + 21].try_into().unwrap());
        assert_eq!(stored_crc, crc32_ieee(&out[p + 4..p + 17]));

        // Running again replaces the existing pHYs chunk rather than duplicating it.
        let out2 = inject_png_phys(&out, PNG_300DPI_PPM).unwrap();
        assert_eq!(out, out2);

        // embed_phys = false validates the PNG header without inserting pHYs.
        let plain = prepare_export_png(png.clone(), false).unwrap();
        assert_eq!(plain, png);
        assert!(prepare_export_png(b"not a png".to_vec(), false).is_err());
    }

    #[test]
    fn sanitize_png_filename_cleans_forbidden_chars_and_reserved_names() {
        assert_eq!(
            sanitize_png_filename("CLIP STUDIO/PAINT:FM-1.png").unwrap(),
            "CLIP STUDIO_PAINT_FM-1.png"
        );
        assert_eq!(
            sanitize_png_filename("../secret?.png").unwrap(),
            "_secret_.png"
        );
        assert_eq!(sanitize_png_filename("CON.png").unwrap(), "_CON.png");
        assert!(sanitize_png_filename("...").is_err());
    }

    #[test]
    fn export_and_import_bundle_icon_images_and_reject_invalid_images() {
        let tmp_dir =
            std::env::temp_dir().join(format!("patty-icon-io-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let icons_dir = tmp_dir.join("icons");
        std::fs::create_dir_all(&icons_dir).unwrap();

        // Create a valid 32x32 PNG and store it under icons/<id>.png.
        let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([40, 120, 220, 255]));
        let mut raw_png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut raw_png),
                image::ImageFormat::Png,
            )
            .unwrap();
        let (id, png) = icons::normalize_icon_png(&raw_png).unwrap();
        icons::save_icon_png(&icons_dir, &id, &png).unwrap();

        // Missing icon ID does not fail export collection; it is reported in `missing`.
        let missing_id = "f".repeat(32);
        let (collected, missing) =
            icons::collect_export_icons(&icons_dir, [id.as_str(), missing_id.as_str()]);
        assert_eq!(collected.len(), 1);
        assert!(collected.contains_key(&id));
        assert_eq!(missing, vec![missing_id.clone()]);

        // Round-trip ExportedConfig with bundled iconImages and WIP settings.
        let mut cfg = Config {
            wip_account_name: "@日本語".into(),
            ..Default::default()
        };
        cfg.profiles[0].bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                icon_image: Some(id.clone()),
                ..Default::default()
            },
        );
        let exported = ExportedConfig {
            config: cfg.clone(),
            lcd: Default::default(),
            window: Default::default(),
            memo: String::new(),
            preferences: Some(Preferences {
                sound_volume: 50.,
                confirm_clear: true,
            }),
            icon_images: Some(collected.clone()),
        };
        let json = serde_json::to_string(&exported).unwrap();
        let parsed = parse_imported_config(&json, "exported.json").unwrap();
        assert_eq!(parsed.icon_images.as_ref().unwrap().len(), 1);
        assert_eq!(parsed.config.wip_account_name, "@日本語");

        // Import into a fresh icons dir restores the PNG file
        let dst_icons = tmp_dir.join("dst_icons");
        icons::import_bundled_icons(&dst_icons, parsed.icon_images.as_ref().unwrap()).unwrap();
        assert!(dst_icons.join(format!("{id}.png")).exists());

        assert!(
            parse_imported_config(&serde_json::to_string(&cfg).unwrap(), "legacy.json").is_err()
        );

        let mut bad_icons = std::collections::BTreeMap::new();
        bad_icons.insert(id.clone(), icons::base64_encode(b"not a png"));
        assert!(icons::import_bundled_icons(&dst_icons, &bad_icons).is_err());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn a_tidied_name_is_asked_about_when_it_is_another_file() {
        let dir = std::env::temp_dir().join(format!("patty-overwrite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("a.png");
        std::fs::write(&there, b"x").unwrap();
        assert!(!needs_overwrite_check(&there, &there, true));
        assert!(needs_overwrite_check(&dir.join("a..png"), &there, true));
        assert!(needs_overwrite_check(&there, &there, false));
        assert!(!needs_overwrite_check(
            &dir.join("b..png"),
            &dir.join("b.png"),
            true
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
