//! Downloads a newer version, then replaces the app and starts it again. The page shows how far it is.

use crate::i18n::t;
use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::{Duration, Instant};

use crate::MainEvents;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The page hears about the download this often at most.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Nothing at all came in for this long.
const STALLED_AFTER: Duration = Duration::from_secs(30);
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// The package is kept in memory until its signature is checked. It is about 15 MB now.
const MAX_PACKAGE_BYTES: u64 = 200 * 1000 * 1000;
/// latest.json is not signed, so it does not decide where packages come from.
const PACKAGES_URL: &str = "https://github.com/smememe/patty/releases/download/";

const DOWNLOAD_FAILED: &str = "ダウンロードできませんでした";
const INSTALL_FAILED: &str = "更新できませんでした";

struct Ready {
    update: Update,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Inner {
    /// The page's number for the download or the update it is showing. News carry it, so that the
    /// page can drop what belongs to one that was called off.
    attempt: u64,
    download: Option<JoinHandle<()>>,
    ready: Option<Ready>,
}

#[derive(Default)]
pub struct State(Mutex<Inner>);

impl State {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
enum Step {
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    Ready {
        version: String,
    },
    /// Not installed yet, because the app could not quit; the download is still there.
    Kept {
        saved: bool,
    },
    Failed {
        error: &'static str,
    },
    /// This copy of the app cannot be replaced from inside.
    Blocked {
        reason: &'static str,
        page: bool,
    },
}

#[derive(Clone, serde::Serialize)]
struct News {
    attempt: u64,
    #[serde(flatten)]
    step: Step,
}

fn tell(app: &AppHandle, attempt: u64, step: Step) {
    if let Err(e) = app.emit_main("update-step", News { attempt, step }) {
        eprintln!("Patty: could not tell the page about the update: {e}");
    }
}

/// Run straight from the disk image, or from where macOS puts a download that was not moved: both
/// are read-only.
#[cfg(target_os = "macos")]
fn blocked() -> Option<Step> {
    let exe = std::env::current_exe().ok()?;
    let contents = exe.parent()?.parent()?;
    let read_only = std::fs::OpenOptions::new()
        .append(true)
        .open(contents.join("Info.plist"))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::ReadOnlyFilesystem);
    let moved = exe
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation");
    (read_only || moved).then_some(Step::Blocked {
        reason: t("Pattyをアプリケーションフォルダに移動してから、Pattyを再起動してください"),
        page: false,
    })
}

/// The portable version has no installer to replace it: the update would go somewhere else.
#[cfg(target_os = "windows")]
fn blocked() -> Option<Step> {
    let exe = std::env::current_exe().ok()?;
    (!exe.with_file_name("uninstall.exe").exists()).then_some(Step::Blocked {
        reason: t("ダウンロードページから最新バージョンをインストールしてください"),
        page: true,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn blocked() -> Option<Step> {
    None
}

/// `version` is the one the page shows: a download of another one is not used for it.
#[tauri::command]
pub fn start_update(app: AppHandle, attempt: u64, version: String) {
    if let Some(step) = blocked() {
        tell(&app, attempt, step);
        return;
    }
    let state = app.state::<State>();
    let mut inner = state.lock();
    inner.attempt = attempt;
    if let Some(old) = inner.download.take() {
        old.abort();
    }
    if let Some(ready) = &inner.ready
        && ready.update.version == version.trim_start_matches('v')
    {
        let version = ready.update.version.clone();
        drop(inner);
        tell(&app, attempt, Step::Ready { version });
        return;
    }
    inner.ready = None;
    let handle = app.clone();
    inner.download = Some(tauri::async_runtime::spawn(async move {
        let result = download(&handle, attempt).await;
        let state = handle.state::<State>();
        let mut inner = state.lock();
        // Called off while the signature was being checked, where it cannot be interrupted.
        if inner.attempt != attempt {
            return;
        }
        let step = match result {
            Ok(ready) => {
                let version = ready.update.version.clone();
                inner.ready = Some(ready);
                Step::Ready { version }
            }
            Err(e) => {
                eprintln!("Patty: could not download the update: {e}");
                Step::Failed {
                    error: t(DOWNLOAD_FAILED),
                }
            }
        };
        drop(inner);
        tell(&handle, attempt, step);
    }));
}

#[tauri::command]
pub fn cancel_update(app: AppHandle, attempt: u64) {
    let state = app.state::<State>();
    let mut inner = state.lock();
    if inner.attempt != attempt {
        return;
    }
    inner.attempt = 0;
    if let Some(download) = inner.download.take() {
        download.abort();
    }
}

async fn download(app: &AppHandle, attempt: u64) -> Result<Ready, String> {
    let handle = app.clone();
    let mut update = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STALLED_AFTER)
        })
        .on_before_exit(move || before_installer(&handle))
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("there is no newer version")?;
    // The limit on the check would also cut off a slow download that is still coming in;
    // `read_timeout` ends one that has stopped.
    update.timeout = None;
    if !update.download_url.as_str().starts_with(PACKAGES_URL) {
        return Err(format!("not a place for packages: {}", update.download_url));
    }
    let version = update.version.clone();
    let mut received = 0u64;
    let mut told: Option<Instant> = None;
    let too_big = AtomicBool::new(false);
    let bytes = {
        let mut download = pin!(update.download(
            |chunk, total| {
                received += chunk as u64;
                if received.max(total.unwrap_or(0)) > MAX_PACKAGE_BYTES {
                    too_big.store(true, Ordering::Relaxed);
                }
                if told.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) || total == Some(received) {
                    told = Some(Instant::now());
                    let version = version.clone();
                    tell(
                        app,
                        attempt,
                        Step::Downloading {
                            version,
                            received,
                            total,
                        },
                    );
                }
            },
            || {},
        ));
        std::future::poll_fn(|cx| {
            let polled = download.as_mut().poll(cx);
            if too_big.load(Ordering::Relaxed) {
                return Poll::Ready(Err("the package is too big".to_string()));
            }
            polled.map_err(|e| e.to_string())
        })
        .await?
    };
    Ok(Ready { update, bytes })
}

/// Saves what is open, like quitting does; `install` follows when that is done.
#[tauri::command]
pub fn install_update(app: AppHandle, attempt: u64) {
    let state = app.state::<State>();
    let inner = state.lock();
    let is_ready = inner.ready.is_some() && inner.attempt == attempt;
    drop(inner);
    if is_ready {
        crate::quit::request_for_update(&app);
    } else {
        let error = t(INSTALL_FAILED);
        tell(&app, attempt, Step::Failed { error });
    }
}

/// The app did not quit, and the update waits. `saved` is false when something could not be saved.
pub fn kept(app: &AppHandle, saved: bool) {
    let attempt = app.state::<State>().lock().attempt;
    tell(app, attempt, Step::Kept { saved });
}

pub enum Outcome {
    Failed,
    Unsaved,
}

pub fn tell_outcome(app: &AppHandle, outcome: Outcome) {
    match outcome {
        Outcome::Unsaved => kept(app, false),
        Outcome::Failed => {
            let attempt = app.state::<State>().lock().attempt;
            let error = t(INSTALL_FAILED);
            tell(app, attempt, Step::Failed { error });
        }
    }
}

fn save_memo() -> bool {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return crate::memo::flush();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    true
}

fn show_tray(app: &AppHandle, shown: bool) {
    if let Some(tray) = app.tray_by_id(crate::TRAY_ID)
        && let Err(e) = tray.set_visible(shown)
    {
        eprintln!("Patty: could not show or hide the tray icon: {e}");
    }
}

/// Windows ends the app right after the installer has started. In place of the plugin's own cleanup,
/// which cannot be undone when the installer does not start.
fn before_installer(app: &AppHandle) {
    save_memo();
    if let Some(shared) = app.try_state::<std::sync::Arc<crate::runtime::Shared>>() {
        shared.release_all_keys();
    }
    show_tray(app, false);
}

/// How long the main thread may take for what it still has to do.
const MAIN_THREAD_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// Replaces the app and starts the new one. Away from the main thread. Comes back only when that failed: the old app is still
/// in place then and goes on running.
pub fn install(app: &AppHandle) -> Outcome {
    // What the MASTER knob set last: nothing more comes from it now.
    crate::master::finish();
    let (done, seen) = std::sync::mpsc::channel();
    // The cheat sheet takes it on the main thread, in the order it was sent there.
    let asked = app.run_on_main_thread(move || {
        let _ = done.send(());
    });
    if asked.is_err() || seen.recv_timeout(MAIN_THREAD_WAIT).is_err() {
        eprintln!("Patty: the cheat sheet may not have what the MASTER knob set last");
    }
    if !save_memo() || !crate::float::flush() {
        return Outcome::Unsaved;
    }
    let state = app.state::<State>();
    let ready = state.lock().ready.take();
    let installed = match ready {
        Some(ready) => {
            // The device would go on showing a time that stands still.
            crate::lcd::go_dark();
            // On Windows this starts the installer and ends the app.
            let installed = ready.update.install(&ready.bytes);
            if installed.is_err() {
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                crate::lcd::light_up();
                // Kept for another try: the password may just have been canceled.
                state.lock().ready.get_or_insert(ready);
            }
            installed.map_err(|e| e.to_string())
        }
        None => Err("nothing was downloaded".into()),
    };
    match installed {
        Ok(()) => app.restart(),
        Err(e) => {
            eprintln!("Patty: could not install the update: {e}");
            if cfg!(target_os = "windows") {
                show_tray(app, true);
            }
            Outcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    /// The check compares with the version in Cargo.toml, while the bundle and the installer take
    /// the one in tauri.conf.json: apart, an updated app would go on asking for the same update.
    #[test]
    fn both_version_numbers_agree() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"));
    }
}
