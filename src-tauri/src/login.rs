//! Start at login.
//!
//! On a Mac this is the login item of macOS itself, which System Settings lists as "Patty".
//! Up to 1.3.1 it was a launch agent.

#[cfg(target_os = "macos")]
mod mac {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::{NSString, NSURL};
    use smappservice_rs::{AppService, ServiceStatus, ServiceType};
    use std::path::{Path, PathBuf};

    /// SMAppServiceStatusRequiresApproval: switched off in System Settings.
    const SWITCHED_OFF: isize = 2;

    pub fn is_on() -> bool {
        AppService::new(ServiceType::MainApp).status() == ServiceStatus::Enabled
    }

    pub fn set(on: bool) -> Result<(), String> {
        let item = AppService::new(ServiceType::MainApp);
        match (on, item.status()) {
            (true, ServiceStatus::Enabled) => Ok(()),
            (true, _) => {
                item.register().map_err(|e| e.to_string())?;
                if item.status() == ServiceStatus::RequiresApproval {
                    AppService::open_system_settings_login_items();
                }
                Ok(())
            }
            (false, ServiceStatus::Enabled | ServiceStatus::RequiresApproval) => {
                item.unregister().map_err(|e| e.to_string())
            }
            (false, _) => Ok(()),
        }
    }

    fn old_agent() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(Path::new(&home).join("Library/LaunchAgents/Patty.plist"))
    }

    /// Only the file Patty wrote: same label, and it starts a Patty.app.
    pub(super) fn is_ours(plist: &str) -> bool {
        plist.contains("<string>Patty</string>")
            && plist.contains("/Patty.app/Contents/MacOS/patty</string>")
    }

    /// From a disk image, or from the copy macOS runs a just downloaded app from, the item would point to a place that goes away.
    pub(super) fn stays(exe: &str) -> bool {
        exe.contains(".app/Contents/MacOS/")
            && !exe.contains("/AppTranslocation/")
            && !exe.starts_with("/Volumes/")
    }

    fn was_switched_off(file: &Path) -> bool {
        let path = NSString::from_str(&file.to_string_lossy());
        let url = NSURL::fileURLWithPath(&path);
        // SAFETY: a class method of macOS 13, which Patty needs anyway; it takes an NSURL and returns an NSInteger.
        let status: isize = unsafe {
            let class: &AnyObject = class!(SMAppService).as_ref();
            msg_send![class, statusForLegacyURL: &*url]
        };
        status == SWITCHED_OFF
    }

    /// Replaces the launch agent of 1.3.1 and before. It is only taken away once the login item is there.
    pub fn replace_old_agent() -> Result<bool, String> {
        let Some(file) = old_agent().filter(|f| f.exists()) else {
            return Ok(false);
        };
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let plist = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
        if !stays(&exe.to_string_lossy()) || !is_ours(&plist) {
            return Ok(false);
        }
        if !was_switched_off(&file) {
            let item = AppService::new(ServiceType::MainApp);
            if item.status() != ServiceStatus::Enabled {
                item.register().map_err(|e| e.to_string())?;
            }
        }
        std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

#[cfg(target_os = "macos")]
pub fn is_on(_: &tauri::AppHandle) -> bool {
    mac::is_on()
}

#[cfg(target_os = "macos")]
pub fn set(_: &tauri::AppHandle, on: bool) -> Result<(), String> {
    mac::set(on)
}

#[cfg(target_os = "macos")]
pub fn replace_old_agent() -> Result<bool, String> {
    mac::replace_old_agent()
}

#[cfg(not(target_os = "macos"))]
pub fn is_on(app: &tauri::AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
pub fn set(app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let item = app.autolaunch();
    if on { item.enable() } else { item.disable() }.map_err(|e| e.to_string())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::mac::{is_ours, stays};

    #[test]
    fn only_the_agent_patty_wrote_is_taken_away() {
        let ours = "<key>Label</key><string>Patty</string><array><string>/Applications/Patty.app/Contents/MacOS/patty</string></array>";
        assert!(is_ours(ours));
        assert!(!is_ours(&ours.replace("Patty.app", "Other.app")));
        assert!(!is_ours(
            &ours.replace("<string>Patty</string>", "<string>Mine</string>")
        ));
    }

    #[test]
    fn no_login_item_for_a_place_that_goes_away() {
        assert!(stays("/Applications/Patty.app/Contents/MacOS/patty"));
        assert!(!stays("/Volumes/Patty/Patty.app/Contents/MacOS/patty"));
        assert!(!stays(
            "/private/var/folders/x/AppTranslocation/y/d/Patty.app/Contents/MacOS/patty"
        ));
        assert!(!stays("/Users/me/target/debug/patty"));
    }
}
