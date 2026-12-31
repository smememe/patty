//! Lists running foreground applications and reads their menu bars so the user can pick a menu
//! item from a tree instead of typing its path by hand.

use crate::i18n::t;
use crate::tf;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub pid: i32,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuNode {
    pub title: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<MenuNode>,
}

/// Whether a top-level menu bar item is the macOS Apple menu (`` / `Apple`) that should be skipped.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_apple_menu(index: usize, title: &str) -> bool {
    let t = title.trim();
    t == "Apple" || t == "\u{f8ff}" || (index == 0 && t.is_empty())
}

/// Filters and cleans raw menu nodes up to `max_depth` levels (excluding empty titles / separators).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn clean_menu_tree(nodes: Vec<MenuNode>, depth: usize, max_depth: usize) -> Vec<MenuNode> {
    if depth == 0 || depth > max_depth {
        return vec![];
    }
    let mut out = Vec::new();
    for (idx, node) in nodes.into_iter().enumerate() {
        let title = node.title.trim().to_string();
        if depth == 1 && is_apple_menu(idx, &title) {
            continue;
        }
        if title.is_empty() {
            continue;
        }
        let children = if depth < max_depth {
            clean_menu_tree(node.children, depth + 1, max_depth)
        } else {
            vec![]
        };
        out.push(MenuNode {
            title,
            enabled: node.enabled,
            children,
        });
    }
    out
}

/// Parses the output of `/usr/bin/lsappinfo metainfo` and `/usr/bin/lsappinfo list` into a
/// front-to-back list of foreground applications (with optional bundle path), excluding `own_pid` and Patty itself.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_lsappinfo_with_paths(
    metainfo: &str,
    list_text: &str,
    own_pid: i32,
) -> Vec<(AppInfo, Option<String>)> {
    // 1. Extract front-to-back ASN order from `bringForwardOrder = "Name" ASN:0x0-0x...: ...`
    let mut order: Vec<String> = Vec::new();
    for line in metainfo.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("bringForwardOrder") {
            for token in trimmed.split_whitespace() {
                if token.starts_with("ASN:") {
                    let asn = token.trim_end_matches(':').to_string();
                    if !asn.is_empty() && !order.contains(&asn) {
                        order.push(asn);
                    }
                }
            }
        }
    }

    // 2. Parse each entry in `lsappinfo list`.
    struct Entry {
        asn: String,
        name: String,
        pid: Option<i32>,
        bundle_path: Option<String>,
        is_foreground: bool,
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut current: Option<Entry> = None;

    for line in list_text.lines() {
        let trimmed = line.trim();
        if let Some((name, asn)) = parse_list_header(trimmed) {
            if let Some(e) = current.take() {
                entries.push(e);
            }
            current = Some(Entry {
                asn,
                name,
                pid: None,
                bundle_path: None,
                is_foreground: false,
            });
            continue;
        }
        if let Some(ref mut e) = current {
            if trimmed.contains("type=\"Foreground\"") {
                e.is_foreground = true;
            }
            if e.bundle_path.is_none()
                && let Some(rest) = trimmed.strip_prefix("bundle path=\"")
                && let Some(end) = rest.find('"')
            {
                let p = rest[..end].trim();
                if p.ends_with(".app") {
                    e.bundle_path = Some(p.to_string());
                }
            }
            if e.pid.is_none()
                && let Some(pid) = parse_pid_field(trimmed)
            {
                e.pid = Some(pid);
            }
        }
    }
    if let Some(e) = current.take() {
        entries.push(e);
    }

    let mut foreground: Vec<(String, AppInfo, Option<String>)> = entries
        .into_iter()
        .filter_map(|e| {
            let pid = e.pid?;
            if !e.is_foreground || pid <= 0 || pid == own_pid {
                return None;
            }
            let lower = e.name.trim().to_lowercase();
            if lower == "patty" || e.name.trim().is_empty() {
                return None;
            }
            Some((
                e.asn,
                AppInfo {
                    pid,
                    name: e.name.trim().to_string(),
                    label: None,
                    icon: None,
                },
                e.bundle_path,
            ))
        })
        .collect();

    foreground.sort_by_key(|(asn, info, _)| {
        let rank = order.iter().position(|a| a == asn).unwrap_or(usize::MAX);
        (rank, info.name.to_lowercase())
    });

    let mut seen_pids = std::collections::HashSet::new();
    foreground
        .into_iter()
        .filter_map(|(_, info, bpath)| {
            if seen_pids.insert(info.pid) {
                Some((info, bpath))
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
pub fn parse_lsappinfo(metainfo: &str, list_text: &str, own_pid: i32) -> Vec<AppInfo> {
    parse_lsappinfo_with_paths(metainfo, list_text, own_pid)
        .into_iter()
        .map(|(info, _)| info)
        .collect()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_list_header(trimmed: &str) -> Option<(String, String)> {
    // Matches `<number>) "<name>" ASN:<asn>:`
    let close_paren = trimmed.find(") \"")?;
    if !trimmed[..close_paren].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let after_quote = &trimmed[close_paren + 3..];
    let asn_pos = after_quote.rfind("\" ASN:")?;
    let name = after_quote[..asn_pos].to_string();
    let asn_part = &after_quote[asn_pos + 2..];
    let asn = asn_part
        .split_whitespace()
        .next()?
        .trim_end_matches(':')
        .to_string();
    Some((name, asn))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_pid_field(trimmed: &str) -> Option<i32> {
    let idx = trimmed.find("pid = ")?;
    let rest = &trimmed[idx + 6..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i32>().ok()
}

/// Parses `lsappinfo info -only name <front>` output such as `"LSDisplayName"="Finder"`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_lsappinfo_front_name(info_text: &str) -> Option<String> {
    for line in info_text.lines() {
        let trimmed = line.trim();
        for key in ["\"LSDisplayName\"=", "\"CFBundleName\"="] {
            if let Some(rest) = trimmed.strip_prefix(key) {
                let unquoted = rest.trim().trim_matches('"').trim();
                if !unquoted.is_empty() {
                    return Some(unquoted.to_string());
                }
            }
        }
    }
    None
}

/// The name of a chosen application as it is while the application is in front. On macOS that is the one in the
/// user's language ("プレビュー" for Preview.app), which Spotlight knows.
pub fn picked_app_name(path: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("/usr/bin/mdls")
        .args(["-name", "kMDItemDisplayName", "-raw", path])
        .output()
        && out.status.success()
    {
        let shown = String::from_utf8_lossy(&out.stdout);
        if shown != "(null)"
            && let Some(name) = app_name_from_path(&shown)
        {
            return Some(name);
        }
    }
    app_name_from_path(path)
}

/// Extracts a clean application display name from a chosen path (`/Applications/Safari.app` -> `Safari`,
/// `C:\Program Files\App\Photoshop.exe` -> `Photoshop`).
pub fn app_name_from_path(path: &str) -> Option<String> {
    let trimmed = path.trim().trim_end_matches(['/', '\\']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    let stem = base
        .strip_suffix(".app")
        .or_else(|| base.strip_suffix(".APP"))
        .or_else(|| base.strip_suffix(".exe"))
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base)
        .trim();
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

/// Strips Windows access-key mnemonics such as `"ファイル(&F)"`, `"新規（&N）..."`, or `"&File"`
/// and any trailing tab-separated shortcut hint (`"新規(&N)\tCtrl+N"` -> `"新規"`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn clean_win_menu_title(raw: &str) -> String {
    let before_tab = raw.split('\t').next().unwrap_or(raw).trim();
    let mut s = before_tab.to_string();
    for (open, close) in [("(&", ")"), ("（&", "）")] {
        while let Some(start) = s.find(open) {
            let after = &s[start + open.len()..];
            if let Some(end) = after.find(close)
                && end <= 4
            {
                s.replace_range(start..start + open.len() + end + close.len(), "");
                continue;
            }
            break;
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push(chars.next().unwrap());
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// An app whose icon was not found is looked up again after this long instead of being remembered as
/// missing: a localized name such as "メモ" (Notes.app) is only found while the app is running, and it
/// may start after Patty (at login).
#[cfg(any(target_os = "macos", target_os = "windows"))]
const ICON_MISS_RETRY: std::time::Duration = std::time::Duration::from_secs(10);

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn icon_misses() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>
{
    static MISSES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    > = std::sync::OnceLock::new();
    MISSES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// True while a lookup for `key` failed less than `ICON_MISS_RETRY` ago.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn icon_missed_recently(key: &str) -> bool {
    icon_misses()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(key)
        .is_some_and(|t| t.elapsed() < ICON_MISS_RETRY)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn record_icon_lookup(key: &str, found: bool) {
    let mut misses = icon_misses().lock().unwrap_or_else(|p| p.into_inner());
    if found {
        misses.remove(key);
    } else {
        misses.insert(key.to_string(), std::time::Instant::now());
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::process::Command;

    use core_foundation::array::{CFArray, CFArrayRef};
    use core_foundation::base::{CFType, CFTypeRef, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::string::{CFString, CFStringRef};

    use crate::config::MENU_DEPTH_MAX;
    use crate::sender;

    type AXUIElementRef = *const c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> i32;
    }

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
    struct NSPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRect {
        origin: NSPoint,
        size: NSSize,
    }

    unsafe fn cls(name: &std::ffi::CStr) -> *mut c_void {
        unsafe { objc_getClass(name.as_ptr()) }
    }

    unsafe fn sel(name: &std::ffi::CStr) -> *mut c_void {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    /// Extracts a PNG byte vector of the requested size for any `.app` bundle via `NSWorkspace.sharedWorkspace.iconForFile:`.
    fn nsworkspace_icon_png(app_path: &str, size: f64) -> Option<Vec<u8>> {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let res = (|| -> Option<Vec<u8>> {
                let msg0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg1: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                let msg_cg: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut NSRect,
                    *mut c_void,
                    *mut c_void,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                let msg_png: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    usize,
                    *mut c_void,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                let msg_len: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_bytes: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const u8 =
                    std::mem::transmute(objc_msgSend as *const ());

                let ws_cls = cls(c"NSWorkspace");
                if ws_cls.is_null() {
                    return None;
                }
                let ws = msg0(ws_cls, sel(c"sharedWorkspace"));
                if ws.is_null() {
                    return None;
                }
                let cf_path = CFString::new(app_path);
                let ns_img = msg1(
                    ws,
                    sel(c"iconForFile:"),
                    cf_path.as_concrete_TypeRef() as *mut c_void,
                );
                if ns_img.is_null() {
                    return None;
                }
                let mut rect = NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size: NSSize {
                        width: size,
                        height: size,
                    },
                };
                let cg_img = msg_cg(
                    ns_img,
                    sel(c"CGImageForProposedRect:context:hints:"),
                    &mut rect,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if cg_img.is_null() {
                    return None;
                }
                let rep_cls = cls(c"NSBitmapImageRep");
                let rep_alloc = msg0(rep_cls, sel(c"alloc"));
                if rep_alloc.is_null() {
                    return None;
                }
                struct ObjcRelease(*mut c_void);
                impl Drop for ObjcRelease {
                    fn drop(&mut self) {
                        if !self.0.is_null() {
                            unsafe {
                                let msg_release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                                    std::mem::transmute(objc_msgSend as *const ());
                                msg_release(self.0, sel(c"release"));
                            }
                        }
                    }
                }
                let rep = msg1(rep_alloc, sel(c"initWithCGImage:"), cg_img);
                if rep.is_null() {
                    return None;
                }
                let _rep_guard = ObjcRelease(rep);
                let dict_cls = cls(c"NSDictionary");
                let empty_dict = msg0(dict_cls, sel(c"dictionary"));
                // NSBitmapImageFileTypePNG = 4
                let data = msg_png(
                    rep,
                    sel(c"representationUsingType:properties:"),
                    4,
                    empty_dict,
                );
                if data.is_null() {
                    return None;
                }
                let len = msg_len(data, sel(c"length"));
                let ptr = msg_bytes(data, sel(c"bytes"));
                if len == 0 || ptr.is_null() {
                    return None;
                }
                Some(std::slice::from_raw_parts(ptr, len).to_vec())
            })();
            objc_autoreleasePoolPop(pool);
            res
        }
    }

    /// Extracts a 32x32 PNG data URL for any `.app` bundle in-process via `NSWorkspace.sharedWorkspace.iconForFile:`.
    fn nsworkspace_icon_data_url(app_path: &str) -> Option<String> {
        let bytes = nsworkspace_icon_png(app_path, 32.0)?;
        Some(format!(
            "data:image/png;base64,{}",
            crate::icons::base64_encode(&bytes)
        ))
    }

    /// Reads the frontmost application's localized name in-process via `NSWorkspace.sharedWorkspace.frontmostApplication.localizedName`.
    fn nsworkspace_frontmost_app() -> Option<String> {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let res = (|| -> Option<String> {
                let msg0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let ws_cls = cls(c"NSWorkspace");
                if ws_cls.is_null() {
                    return None;
                }
                let ws = msg0(ws_cls, sel(c"sharedWorkspace"));
                if ws.is_null() {
                    return None;
                }
                let front = msg0(ws, sel(c"frontmostApplication"));
                if front.is_null() {
                    return None;
                }
                let ns_name = msg0(front, sel(c"localizedName"));
                if ns_name.is_null() {
                    return None;
                }
                let cf_str = CFString::wrap_under_get_rule(ns_name as CFStringRef);
                let name = cf_str.to_string().trim().to_string();
                if name.is_empty() { None } else { Some(name) }
            })();
            objc_autoreleasePoolPop(pool);
            res
        }
    }

    struct Element(CFType);

    impl Element {
        fn raw(&self) -> AXUIElementRef {
            self.0.as_CFTypeRef()
        }

        fn attr(&self, name: &str) -> Option<CFType> {
            let mut value: CFTypeRef = std::ptr::null();
            let key = CFString::new(name);
            let err = unsafe {
                AXUIElementCopyAttributeValue(self.raw(), key.as_concrete_TypeRef(), &mut value)
            };
            if err != 0 || value.is_null() {
                return None;
            }
            Some(unsafe { CFType::wrap_under_create_rule(value) })
        }

        fn element(&self, name: &str) -> Option<Element> {
            self.attr(name).map(Element)
        }

        fn string_attr(&self, name: &str) -> String {
            self.attr(name)
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string())
                .unwrap_or_default()
        }

        fn title(&self) -> String {
            let t = self.string_attr("AXTitle");
            if !t.trim().is_empty() {
                return t;
            }
            // No need to fall back to AXDescription for separators, which should stay empty.
            String::new()
        }

        fn enabled(&self) -> bool {
            self.attr("AXEnabled")
                .and_then(|v| v.downcast::<CFBoolean>())
                .map(bool::from)
                .unwrap_or(true)
        }

        fn children(&self) -> Vec<Element> {
            let Some(v) = self.attr("AXChildren") else {
                return vec![];
            };
            if v.type_of() != CFArray::<CFType>::type_id() {
                return vec![];
            }
            let arr: CFArray<CFType> =
                unsafe { CFArray::wrap_under_get_rule(v.as_CFTypeRef() as CFArrayRef) };
            arr.iter().map(|c| Element(c.clone())).collect()
        }
    }

    pub fn running_apps() -> Result<Vec<AppInfo>, String> {
        let metainfo = Command::new("/usr/bin/lsappinfo")
            .arg("metainfo")
            .output()
            .map_err(|e| tf!("起動中のアプリケーション一覧を取得できませんでした: {e}"; e = e))?;
        let list_out = Command::new("/usr/bin/lsappinfo")
            .arg("list")
            .output()
            .map_err(|e| tf!("起動中のアプリケーション一覧を取得できませんでした: {e}"; e = e))?;
        let meta_str = String::from_utf8_lossy(&metainfo.stdout);
        let list_str = String::from_utf8_lossy(&list_out.stdout);
        let own_pid = std::process::id() as i32;
        let parsed = parse_lsappinfo_with_paths(&meta_str, &list_str, own_pid);
        let out = parsed
            .into_iter()
            .map(|(mut info, bpath)| {
                info.icon = bpath
                    .as_deref()
                    .and_then(icon_for_bundle_path)
                    .or_else(|| app_icon(&info.name));
                info
            })
            .collect();
        Ok(out)
    }

    fn icon_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, Option<String>>>
    {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<String, Option<String>>>,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    fn resolve_icns_in_bundle(bundle: &std::path::Path) -> Option<std::path::PathBuf> {
        let res_dir = bundle.join("Contents").join("Resources");
        if !res_dir.is_dir() {
            return None;
        }
        let plist = bundle.join("Contents").join("Info.plist");
        if plist.is_file() {
            for key in ["CFBundleIconFile", "CFBundleIconName"] {
                if let Ok(out) = Command::new("/usr/libexec/PlistBuddy")
                    .args(["-c", &format!("Print :{key}"), &plist.display().to_string()])
                    .output()
                    && out.status.success()
                {
                    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !raw.is_empty() {
                        let fname = if raw.ends_with(".icns") {
                            raw
                        } else {
                            format!("{raw}.icns")
                        };
                        let candidate = res_dir.join(&fname);
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
            }
        }
        for fallback in ["AppIcon.icns", "icon.icns"] {
            let p = res_dir.join(fallback);
            if p.is_file() {
                return Some(p);
            }
        }
        std::fs::read_dir(&res_dir)
            .ok()?
            .flatten()
            .find_map(|entry| {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("icns") {
                    Some(p)
                } else {
                    None
                }
            })
    }

    fn convert_icns_to_data_url(icns_path: &std::path::Path) -> Option<String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = std::env::temp_dir().join(format!("patty-icon-{}-{n}.png", std::process::id()));
        let status = Command::new("/usr/bin/sips")
            .args([
                "-s",
                "format",
                "png",
                "-z",
                "32",
                "32",
                &icns_path.display().to_string(),
                "--out",
                &tmp.display().to_string(),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
        let bytes = std::fs::read(&tmp).ok();
        let _ = std::fs::remove_file(&tmp);
        let bytes = bytes?;
        if bytes.is_empty() {
            return None;
        }
        Some(format!(
            "data:image/png;base64,{}",
            crate::icons::base64_encode(&bytes)
        ))
    }

    fn icon_for_bundle_path(bundle_path: &str) -> Option<String> {
        let key = format!("bundle:{bundle_path}");
        if let Some(cached) = icon_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
            .cloned()
        {
            return cached;
        }
        // Fast in-process extraction via NSWorkspace (handles .icns, Assets.car, and bundle icons in <1ms),
        // with PlistBuddy + sips as a fallback.
        let url = nsworkspace_icon_data_url(bundle_path).or_else(|| {
            let icns = resolve_icns_in_bundle(std::path::Path::new(bundle_path));
            icns.as_deref().and_then(convert_icns_to_data_url)
        });
        icon_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, url.clone());
        url
    }

    /// Finds an app bundle in /Applications or /System/Applications whose Finder name (in the
    /// user's language) is `name`, via Spotlight (`mdfind`). None if Spotlight is off or no match.
    fn spotlight_app_by_display_name(name: &str) -> Option<std::path::PathBuf> {
        if name.chars().any(|c| c.is_control()) {
            return None;
        }
        let esc = name.replace('\\', "\\\\").replace('\'', "\\'");
        let query = format!(
            "kMDItemContentType == 'com.apple.application-bundle' && \
             (kMDItemDisplayName == '{esc}.app'c || kMDItemDisplayName == '{esc}'c)"
        );
        let out = Command::new("/usr/bin/mdfind")
            .args([
                "-onlyin",
                "/Applications",
                "-onlyin",
                "/System/Applications",
                &query,
            ])
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(std::path::PathBuf::from)
            .find(|p| p.extension().is_some_and(|e| e == "app") && p.is_dir())
    }

    fn find_bundle_for_name(app_name: &str) -> Option<std::path::PathBuf> {
        let clean = app_name.trim();
        if clean.is_empty() {
            return None;
        }
        if clean.ends_with(".app") && std::path::Path::new(clean).is_dir() {
            return Some(std::path::PathBuf::from(clean));
        }
        let target_file = format!("{}.app", clean.to_lowercase());
        let roots = [
            "/Applications",
            "/System/Applications",
            "/System/Applications/Utilities",
            "/System/Library/CoreServices",
        ];
        // Direct match first (`/Applications/Safari.app`), then up to 2 subfolder levels
        // (`/Applications/CLIP STUDIO 1.5/App/CLIP STUDIO PAINT.app`).
        for root in roots {
            let root_path = std::path::Path::new(root);
            let direct = root_path.join(format!("{clean}.app"));
            if direct.is_dir() {
                return Some(direct);
            }
        }
        fn search_dir(
            dir: &std::path::Path,
            target_lower: &str,
            depth: usize,
        ) -> Option<std::path::PathBuf> {
            if depth == 0 {
                return None;
            }
            for entry in std::fs::read_dir(dir).ok()?.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let fname = entry.file_name().to_string_lossy().to_lowercase();
                if fname == target_lower {
                    return Some(p);
                }
                if !fname.ends_with(".app")
                    && let Some(found) = search_dir(&p, target_lower, depth - 1)
                {
                    return Some(found);
                }
            }
            None
        }
        for root in roots {
            if let Some(found) = search_dir(std::path::Path::new(root), &target_file, 3) {
                return Some(found);
            }
        }
        // A localized display name (e.g. "メモ" -> Notes.app), found even when the app is not running.
        // Spotlight keeps the name in the user's language; Patty's own process would get the
        // English one ("Notes") from NSFileManager, as Patty has no Japanese localization.
        if let Some(found) = spotlight_app_by_display_name(clean) {
            return Some(found);
        }
        // Also check running processes via lsappinfo list in case the app has a localized display name (e.g. "メモ" -> Notes.app).
        if let Ok(list_out) = Command::new("/usr/bin/lsappinfo").arg("list").output() {
            let list_str = String::from_utf8_lossy(&list_out.stdout);
            for (info, bpath) in parse_lsappinfo_with_paths("", &list_str, -1) {
                if info.name.eq_ignore_ascii_case(clean)
                    && let Some(bp) = bpath
                {
                    return Some(std::path::PathBuf::from(bp));
                }
            }
        }
        None
    }

    /// Returns a 32x32 PNG data URL (`data:image/png;base64,...`) for an application name or bundle path.
    pub fn app_icon(app_name: &str) -> Option<String> {
        let key = format!("name:{}", app_name.trim().to_lowercase());
        if let Some(cached) = icon_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
            .cloned()
        {
            return cached;
        }
        if icon_missed_recently(&key) {
            return None;
        }
        let bundle = find_bundle_for_name(app_name);
        let url = bundle
            .as_ref()
            .and_then(|b| b.to_str())
            .and_then(icon_for_bundle_path);
        record_icon_lookup(&key, url.is_some());
        if url.is_some() {
            icon_cache()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(key, url.clone());
        }
        url
    }

    /// Extracts a high-resolution (target 256px) PNG for an application name or `.app` path.
    /// Caller should pass the bytes through `icons::normalize_icon_png` to guarantee <= 256px.
    pub fn app_icon_png_256(target: &str) -> Result<Vec<u8>, String> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Err(t("アプリケーションが指定されていません").into());
        }
        let bundle = if std::path::Path::new(trimmed).exists() {
            std::path::PathBuf::from(trimmed)
        } else {
            find_bundle_for_name(trimmed).ok_or_else(
                || tf!("アプリケーションが見つかりませんでした ({trimmed})"; trimmed = trimmed),
            )?
        };
        // Resolve symlinks (e.g. /Applications/Safari.app -> /System/Cryptexes/...) so
        // NSWorkspace.iconForFile: does not overlay an alias arrow badge on the icon.
        let resolved = std::fs::canonicalize(&bundle).unwrap_or(bundle);
        let path_str = resolved
            .to_str()
            .ok_or_else(|| t("アプリケーションのパスが正しくありません").to_string())?;
        nsworkspace_icon_png(path_str, 256.0)
            .ok_or_else(|| tf!("アプリケーションのアイコンを取得できませんでした ({trimmed})"; trimmed = trimmed))
    }

    /// Finds a running regular (`NSApplicationActivationPolicyRegular`) `NSRunningApplication`
    /// matching `app_name` (via `normalize_app_id`). Must be called inside an active autorelease pool.
    unsafe fn nsworkspace_find_running_app(app_name: &str) -> *mut c_void {
        let target = crate::config::normalize_app_id(app_name);
        if target.is_empty() {
            return std::ptr::null_mut();
        }
        let msg0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let msg_count: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let msg_at: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let msg_bool: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let msg_isize: unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };

        let ws_cls = unsafe { cls(c"NSWorkspace") };
        if ws_cls.is_null() {
            return std::ptr::null_mut();
        }
        let ws = unsafe { msg0(ws_cls, sel(c"sharedWorkspace")) };
        if ws.is_null() {
            return std::ptr::null_mut();
        }
        let apps = unsafe { msg0(ws, sel(c"runningApplications")) };
        if apps.is_null() {
            return std::ptr::null_mut();
        }
        let count = unsafe { msg_count(apps, sel(c"count")) };
        let sel_at = unsafe { sel(c"objectAtIndex:") };
        let sel_terminated = unsafe { sel(c"isTerminated") };
        let sel_policy = unsafe { sel(c"activationPolicy") };
        let sel_name = unsafe { sel(c"localizedName") };

        let msg_pid: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32 =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let sel_pid = unsafe { sel(c"processIdentifier") };
        let own = std::process::id() as i32;

        // NSApplicationActivationPolicyRegular == 0 (skip Accessory / Prohibited helpers, but not
        // Patty itself, which is one while it is not in the Dock).
        for i in 0..count {
            let app = unsafe { msg_at(apps, sel_at, i) };
            if app.is_null()
                || unsafe { msg_bool(app, sel_terminated) }
                || (unsafe { msg_isize(app, sel_policy) } != 0
                    && unsafe { msg_pid(app, sel_pid) } != own)
            {
                continue;
            }
            let ns_name = unsafe { msg0(app, sel_name) };
            if ns_name.is_null() {
                continue;
            }
            let name = unsafe { CFString::wrap_under_get_rule(ns_name as CFStringRef) }.to_string();
            if crate::config::normalize_app_id(&name) == target {
                return app;
            }
        }
        std::ptr::null_mut()
    }

    pub fn is_app_running(app_name: &str) -> bool {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let found = !nsworkspace_find_running_app(app_name).is_null();
            objc_autoreleasePoolPop(pool);
            found
        }
    }

    /// Returns the `.app` bundle path of a running application matching `app_name`, if available.
    fn nsworkspace_running_app_bundle_path(app_name: &str) -> Option<String> {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let res = (|| -> Option<String> {
                let app = nsworkspace_find_running_app(app_name);
                if app.is_null() {
                    return None;
                }
                let msg0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let url = msg0(app, sel(c"bundleURL"));
                if url.is_null() {
                    return None;
                }
                let ns_path = msg0(url, sel(c"path"));
                if ns_path.is_null() {
                    return None;
                }
                let path = CFString::wrap_under_get_rule(ns_path as CFStringRef).to_string();
                if path.is_empty() { None } else { Some(path) }
            })();
            objc_autoreleasePoolPop(pool);
            res
        }
    }

    pub fn activate_app(app_name: &str) -> Result<(), String> {
        let target = app_name.trim();
        if !is_app_running(target) {
            return Err(tf!("実行できませんでした。{target}を起動してください"; target = target));
        }
        // `NSRunningApplication.activateWithOptions(NSApplicationActivateIgnoringOtherApps)`
        // was deprecated in macOS 14 and no longer brings apps to front on macOS 26.
        // Use `/usr/bin/open -a` with the running app's bundle path (or name) instead.
        let open_arg = nsworkspace_running_app_bundle_path(target).unwrap_or_else(|| target.into());
        let status = Command::new("/usr/bin/open")
            .args(["-a", &open_arg])
            .status()
            .map_err(
                |e| tf!("{target}を前面に表示できませんでした: {e}"; target = target, e = e),
            )?;
        if status.success() {
            Ok(())
        } else {
            Err(tf!("{target}を前面に表示できませんでした"; target = target))
        }
    }

    pub fn query_frontmost_app() -> Option<String> {
        if let Some(name) = nsworkspace_frontmost_app() {
            return Some(name);
        }
        let front_out = Command::new("/usr/bin/lsappinfo")
            .arg("front")
            .output()
            .ok()?;
        let asn = String::from_utf8_lossy(&front_out.stdout)
            .trim()
            .to_string();
        if asn.is_empty() || !asn.starts_with("ASN:") {
            return None;
        }
        let info_out = Command::new("/usr/bin/lsappinfo")
            .args(["info", "-only", "name", &asn])
            .output()
            .ok()?;
        let info_str = String::from_utf8_lossy(&info_out.stdout);
        parse_lsappinfo_front_name(&info_str)
    }

    fn read_raw_items(items: Vec<Element>, depth: usize) -> Vec<MenuNode> {
        if depth > MENU_DEPTH_MAX {
            return vec![];
        }
        let mut nodes = Vec::new();
        for item in items {
            let title = item.title();
            let enabled = item.enabled();
            let children = if depth < MENU_DEPTH_MAX {
                let sub_items: Vec<Element> = item
                    .children()
                    .into_iter()
                    .flat_map(|menu| menu.children())
                    .collect();
                read_raw_items(sub_items, depth + 1)
            } else {
                vec![]
            };
            nodes.push(MenuNode {
                title,
                enabled,
                children,
            });
        }
        nodes
    }

    pub fn app_menus(pid: i32) -> Result<Vec<MenuNode>, String> {
        if !sender::is_trusted() {
            return Err(t(
                "「アクセシビリティ」の許可がないため、メニュー項目を取得できませんでした",
            )
            .into());
        }
        if pid <= 0 {
            return Err(t("アプリケーションが指定されていません").into());
        }
        let raw_app = unsafe { AXUIElementCreateApplication(pid) };
        if raw_app.is_null() {
            return Err(t("アプリケーションのメニュー項目を取得できませんでした").into());
        }
        let app = Element(unsafe { CFType::wrap_under_create_rule(raw_app) });
        let bar = app.element("AXMenuBar").ok_or(
            t("このアプリケーションのメニュー項目を取得できませんでした。アプリケーションが起動しているか確認してください"),
        )?;
        let raw = read_raw_items(bar.children(), 1);
        let tree = clean_menu_tree(raw, 1, MENU_DEPTH_MAX);
        if tree.is_empty() {
            return Err(t("取得できるメニュー項目がありませんでした").into());
        }
        Ok(tree)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};

    use crate::config::MENU_DEPTH_MAX;
    use std::ffi::c_void;
    use std::iter::once;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, SIZE};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
        CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded, IUIAutomation,
        IUIAutomationCondition, IUIAutomationElement, IUIAutomationElementArray,
        IUIAutomationExpandCollapsePattern, TreeScope_Children, TreeScope_Subtree,
        UIA_ControlTypePropertyId, UIA_ExpandCollapsePatternId, UIA_MenuBarControlTypeId,
        UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_SeparatorControlTypeId,
    };
    use windows::Win32::UI::Shell::{
        IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
        SIIGBF_ICONONLY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GetClassNameW,
        GetForegroundWindow, GetMenu, GetMenuItemCount, GetMenuState, GetMenuStringW, GetSubMenu,
        GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, HMENU, IsHungAppWindow, IsIconic, IsWindowVisible, MF_BYPOSITION,
        MF_DISABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, SW_RESTORE, SetForegroundWindow,
        ShowWindow, WS_EX_TOOLWINDOW,
    };
    use windows::core::{BOOL, Interface, PCWSTR, PWSTR, w};

    /// The two windows of a UWP app: the frame Windows draws, and the app's own inside it.
    const UWP_FRAME: PCWSTR = w!("ApplicationFrameWindow");
    const UWP_WINDOW: PCWSTR = w!("Windows.UI.Core.CoreWindow");

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFileInfoW(
            path: *const u16,
            file_attributes: u32,
            psfi: *mut ShFileInfoW,
            cb_file_info: u32,
            flags: u32,
        ) -> usize;
        fn SHGetImageList(i_image_list: i32, riid: *const [u8; 16], ppv: *mut *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetIconInfo(hicon: *mut c_void, piconinfo: *mut IconInfo) -> i32;
        fn DestroyIcon(hicon: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
        fn GetObjectW(h: *mut c_void, c: i32, pv: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BitmapInfoHeader,
            usage: u32,
        ) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    #[repr(C)]
    struct ShFileInfoW {
        hicon: *mut c_void,
        i_icon: i32,
        dw_attributes: u32,
        sz_display_name: [u16; 260],
        sz_type_name: [u16; 80],
    }

    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: *mut c_void,
        hbm_color: *mut c_void,
    }

    #[repr(C)]
    struct Bitmap {
        bm_type: i32,
        bm_width: i32,
        bm_height: i32,
        bm_width_bytes: i32,
        bm_planes: u16,
        bm_bits_pixel: u16,
        bm_bits: *mut c_void,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    struct IconGuard(*mut c_void);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DestroyIcon(self.0);
                }
            }
        }
    }

    struct BitmapGuard(*mut c_void);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DeleteObject(self.0);
                }
            }
        }
    }

    struct DcGuard(*mut c_void);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DeleteDC(self.0);
                }
            }
        }
    }

    const SHGFI_ICON: u32 = 0x0000_0100;
    const SHGFI_LARGEICON: u32 = 0x0000_0000;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;
    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const RRF_RT_REG_EXPAND_SZ: u32 = 0x0000_0004;

    pub(super) fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return None;
        }
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(rgba).ok()?;
        }
        Some(out)
    }

    fn read_dib_bgra(
        hdc: *mut c_void,
        hbm: *mut c_void,
        width: i32,
        height: i32,
    ) -> Option<Vec<u8>> {
        if width <= 0 || height <= 0 || width > 256 || height > 256 {
            return None;
        }
        let mut bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: width,
            bi_height: -height, // top-down DIB
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = unsafe {
            GetDIBits(
                hdc,
                hbm,
                0,
                height as u32,
                buf.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        if lines == 0 {
            return None;
        }
        Some(buf)
    }

    fn extract_hicon_rgba(hicon: *mut c_void) -> Option<(u32, u32, Vec<u8>)> {
        let mut info = IconInfo {
            f_icon: 0,
            x_hotspot: 0,
            y_hotspot: 0,
            hbm_mask: std::ptr::null_mut(),
            hbm_color: std::ptr::null_mut(),
        };
        if unsafe { GetIconInfo(hicon, &mut info) } == 0 {
            return None;
        }
        let _mask_guard = BitmapGuard(info.hbm_mask);
        let _color_guard = BitmapGuard(info.hbm_color);

        let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        if hdc.is_null() {
            return None;
        }
        let _dc_guard = DcGuard(hdc);

        if !info.hbm_color.is_null() {
            let mut bm = Bitmap {
                bm_type: 0,
                bm_width: 0,
                bm_height: 0,
                bm_width_bytes: 0,
                bm_planes: 0,
                bm_bits_pixel: 0,
                bm_bits: std::ptr::null_mut(),
            };
            if unsafe {
                GetObjectW(
                    info.hbm_color,
                    std::mem::size_of::<Bitmap>() as i32,
                    &mut bm as *mut Bitmap as *mut c_void,
                )
            } == 0
            {
                return None;
            }
            let w = bm.bm_width;
            let h = bm.bm_height.abs();
            let mut pixels = read_dib_bgra(hdc, info.hbm_color, w, h)?;
            let mut has_alpha = false;
            for px in pixels.as_chunks_mut::<4>().0 {
                px.swap(0, 2); // BGRA -> RGBA
                if px[3] != 0 {
                    has_alpha = true;
                }
            }
            if !has_alpha && !info.hbm_mask.is_null() {
                if let Some(mask) = read_dib_bgra(hdc, info.hbm_mask, w, h) {
                    for (px, m) in pixels
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(mask.as_chunks::<4>().0.iter())
                    {
                        // In an icon AND mask, 0 (black) is opaque and non-zero (white) is transparent.
                        px[3] = if m[0] == 0 { 255 } else { 0 };
                    }
                } else {
                    for px in pixels.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
            }
            return Some((w as u32, h as u32, pixels));
        }

        // Monochrome icon: hbm_mask has AND mask in the top half and XOR mask in the bottom half.
        if !info.hbm_mask.is_null() {
            let mut bm = Bitmap {
                bm_type: 0,
                bm_width: 0,
                bm_height: 0,
                bm_width_bytes: 0,
                bm_planes: 0,
                bm_bits_pixel: 0,
                bm_bits: std::ptr::null_mut(),
            };
            if unsafe {
                GetObjectW(
                    info.hbm_mask,
                    std::mem::size_of::<Bitmap>() as i32,
                    &mut bm as *mut Bitmap as *mut c_void,
                )
            } == 0
            {
                return None;
            }
            let w = bm.bm_width;
            let total_h = bm.bm_height.abs();
            let h = total_h / 2;
            if h <= 0 {
                return None;
            }
            let raw = read_dib_bgra(hdc, info.hbm_mask, w, total_h)?;
            let half_bytes = (w as usize) * (h as usize) * 4;
            let and_mask = &raw[..half_bytes];
            let xor_mask = &raw[half_bytes..half_bytes * 2];
            let mut pixels = vec![0u8; half_bytes];
            for ((dst, a), x) in pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(and_mask.as_chunks::<4>().0.iter())
                .zip(xor_mask.as_chunks::<4>().0.iter())
            {
                let opaque = a[0] == 0;
                dst[0] = x[2];
                dst[1] = x[1];
                dst[2] = x[0];
                dst[3] = if opaque { 255 } else { 0 };
            }
            return Some((w as u32, h as u32, pixels));
        }

        None
    }

    fn icon_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
        static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn path_cache() -> &'static Mutex<HashMap<String, String>> {
        static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn remember_app_path(stem: &str, full_path: &str) {
        let key = stem.trim().to_lowercase();
        if key.is_empty() || full_path.trim().is_empty() {
            return;
        }
        path_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, full_path.to_string());
    }

    /// The shell reads icons only on a thread where COM is on.
    struct ShellCom(bool);

    impl ShellCom {
        fn init() -> Self {
            // On already in another mode: nothing to undo then.
            Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
        }
    }

    impl Drop for ShellCom {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn icon_for_exe_path(path: &str) -> Option<String> {
        let key = format!("path:{}", path.trim().to_lowercase());
        if let Some(cached) = icon_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
            .cloned()
        {
            return cached;
        }

        if let Some(png) = store_app_icon_png(path, 64) {
            let url = Some(format!(
                "data:image/png;base64,{}",
                crate::icons::base64_encode(&png)
            ));
            icon_cache()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(key, url.clone());
            return url;
        }

        let _com = ShellCom::init();
        let wide: Vec<u16> = path.encode_utf16().chain(once(0)).collect();
        let mut shfi = ShFileInfoW {
            hicon: std::ptr::null_mut(),
            i_icon: 0,
            dw_attributes: 0,
            sz_display_name: [0; 260],
            sz_type_name: [0; 80],
        };
        let ok = unsafe {
            SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut shfi,
                std::mem::size_of::<ShFileInfoW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        let _icon_guard = IconGuard(shfi.hicon);

        let url = if ok != 0 && !shfi.hicon.is_null() {
            extract_hicon_rgba(shfi.hicon)
                .and_then(|(w, h, rgba)| encode_rgba_png(w, h, &rgba))
                .map(|bytes| {
                    format!(
                        "data:image/png;base64,{}",
                        crate::icons::base64_encode(&bytes)
                    )
                })
        } else {
            None
        };

        // One that could not be read is asked for again: it may be there the next time.
        if url.is_some() {
            icon_cache()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(key, url.clone());
        }
        url
    }

    fn reg_read_default_string(root: isize, sub_key: &str) -> Option<String> {
        let sub_w: Vec<u16> = sub_key.encode_utf16().chain(once(0)).collect();
        let mut size_bytes: u32 = 0;
        let status = unsafe {
            RegGetValueW(
                root,
                sub_w.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size_bytes,
            )
        };
        if status != 0 || size_bytes < 2 {
            return None;
        }
        let mut buf = vec![0u16; (size_bytes as usize).div_ceil(2)];
        let status = unsafe {
            RegGetValueW(
                root,
                sub_w.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut c_void,
                &mut size_bytes,
            )
        };
        if status != 0 {
            return None;
        }
        let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let raw = String::from_utf16_lossy(&buf[..nul_pos]);
        let cleaned = raw.trim().trim_matches('"').trim().to_string();
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        }
    }

    fn find_exe_in_app_paths(stem: &str) -> Option<String> {
        let exe = if stem.to_lowercase().ends_with(".exe") {
            stem.to_string()
        } else {
            format!("{stem}.exe")
        };
        let sub_key = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe}");
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Some(p) = reg_read_default_string(root, &sub_key)
                && Path::new(&p).is_file()
            {
                return Some(p);
            }
        }
        None
    }

    fn find_exe_in_running_windows(stem_lower: &str) -> Option<String> {
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                return BOOL(1);
            }
            let pid = window_pid(hwnd);
            if pid != 0 {
                let list = unsafe { &mut *(lparam.0 as *mut Vec<u32>) };
                list.push(pid);
            }
            BOOL(1)
        }
        let mut pids: Vec<u32> = Vec::new();
        let lparam = LPARAM(&mut pids as *mut Vec<u32> as isize);
        let _ = unsafe { EnumWindows(Some(enum_cb), lparam) };
        let mut seen = HashSet::new();
        for pid in pids {
            if !seen.insert(pid) {
                continue;
            }
            if let Some(full) = process_image_path(pid)
                && let Some(name) = app_name_from_path(&full)
            {
                remember_store_app(pid, &full);
                remember_app_path(&name, &full);
                if name.to_lowercase() == stem_lower {
                    return Some(full);
                }
            }
        }
        None
    }

    fn find_exe_in_install_dirs(stem_lower: &str) -> Option<String> {
        use std::collections::VecDeque;

        const MAX_DEPTH: usize = 4;
        const MAX_VISITED: usize = 4000;
        const TIME_BUDGET: Duration = Duration::from_millis(250);

        let target_file = if stem_lower.ends_with(".exe") {
            stem_lower.to_string()
        } else {
            format!("{stem_lower}.exe")
        };
        let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(v) = std::env::var(env_key)
                && !v.trim().is_empty()
            {
                let p = PathBuf::from(v);
                if p.is_dir() {
                    queue.push_back((p, 0));
                }
            }
        }
        if let Ok(v) = std::env::var("LOCALAPPDATA")
            && !v.trim().is_empty()
        {
            let p = PathBuf::from(v).join("Programs");
            if p.is_dir() {
                queue.push_back((p, 0));
            }
        }

        let deadline = Instant::now() + TIME_BUDGET;
        let mut visited: usize = 0;

        while let Some((dir, depth)) = queue.pop_front() {
            if visited >= MAX_VISITED || Instant::now() >= deadline {
                break;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                visited += 1;
                if visited >= MAX_VISITED || Instant::now() >= deadline {
                    return None;
                }
                let fname = entry.file_name().to_string_lossy().to_lowercase();
                let path = entry.path();
                if fname == target_file && path.is_file() {
                    return Some(path.display().to_string());
                }
                if depth + 1 < MAX_DEPTH && path.is_dir() {
                    queue.push_back((path, depth + 1));
                }
            }
        }
        None
    }

    fn find_exe_for_name(app_name: &str) -> Option<String> {
        let clean = app_name.trim();
        if clean.is_empty() {
            return None;
        }
        if Path::new(clean).is_file() {
            return Some(clean.to_string());
        }
        let lower = clean.to_lowercase();
        if let Some(cached_path) = path_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&lower)
            .cloned()
            && Path::new(&cached_path).is_file()
        {
            return Some(cached_path);
        }
        if let Some(found) = find_exe_in_running_windows(&lower) {
            return Some(found);
        }
        if let Some(found) = find_exe_in_app_paths(clean) {
            remember_app_path(clean, &found);
            return Some(found);
        }
        // File Explorer sits in the Windows folder itself, outside the places searched below.
        if matches!(lower.as_str(), "explorer" | "explorer.exe")
            && let Ok(root) = std::env::var("SystemRoot")
        {
            let found = Path::new(&root).join("explorer.exe");
            if found.is_file() {
                let found = found.display().to_string();
                remember_app_path(clean, &found);
                return Some(found);
            }
        }
        if let Some(found) = find_exe_in_install_dirs(&lower) {
            remember_app_path(clean, &found);
            return Some(found);
        }
        None
    }

    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(filename: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(
            filename: *const u16,
            handle: u32,
            len: u32,
            data: *mut c_void,
        ) -> i32;
        fn VerQueryValueW(
            block: *const c_void,
            sub_block: *const u16,
            buffer: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }

    fn query_file_description(buf: &[u8], lang: u16, cp: u16) -> Option<String> {
        let sub: Vec<u16> = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription")
            .encode_utf16()
            .chain(once(0))
            .collect();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let ok = unsafe {
            VerQueryValueW(
                buf.as_ptr() as *const c_void,
                sub.as_ptr(),
                &mut ptr,
                &mut len,
            )
        };
        if ok == 0 || ptr.is_null() || len == 0 {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
        let nul_pos = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let raw = String::from_utf16_lossy(&slice[..nul_pos]);
        let trimmed = raw.trim();
        let text = trimmed
            .strip_suffix(".exe")
            .or_else(|| trimmed.strip_suffix(".EXE"))
            .unwrap_or(trimmed)
            .trim()
            .to_string();
        if text.is_empty() { None } else { Some(text) }
    }

    fn file_description_from_path(path: &str) -> Option<String> {
        let wide: Vec<u16> = path.encode_utf16().chain(once(0)).collect();
        let mut dummy: u32 = 0;
        let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), &mut dummy) };
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let ok =
            unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr() as *mut c_void) };
        if ok == 0 {
            return None;
        }

        let trans_sub: Vec<u16> = "\\VarFileInfo\\Translation"
            .encode_utf16()
            .chain(once(0))
            .collect();
        let mut trans_ptr: *mut c_void = std::ptr::null_mut();
        let mut trans_len: u32 = 0;
        if unsafe {
            VerQueryValueW(
                buf.as_ptr() as *const c_void,
                trans_sub.as_ptr(),
                &mut trans_ptr,
                &mut trans_len,
            )
        } != 0
            && !trans_ptr.is_null()
            && trans_len >= 4
        {
            let count = (trans_len as usize) / 4;
            let pairs = unsafe { std::slice::from_raw_parts(trans_ptr as *const [u16; 2], count) };
            for &[lang, cp] in pairs {
                if let Some(desc) = query_file_description(&buf, lang, cp) {
                    return Some(desc);
                }
            }
        }
        for (lang, cp) in [(0x0411u16, 0x04b0u16), (0x0409u16, 0x04b0u16)] {
            if let Some(desc) = query_file_description(&buf, lang, cp) {
                return Some(desc);
            }
        }
        None
    }

    fn process_image_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        };
        let _ = unsafe { CloseHandle(handle) };
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    fn app_name_for_pid(pid: u32) -> Option<String> {
        let full = process_image_path(pid)?;
        let name = app_name_from_path(&full)?;
        remember_app_path(&name, &full);
        Some(name)
    }

    /// The process a window belongs to. A UWP app (Calculator, Settings) is drawn inside a frame
    /// that another process owns, so there it is the process of the window in the frame.
    fn window_pid(hwnd: HWND) -> u32 {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if !has_class(hwnd, UWP_FRAME) {
            return pid;
        }
        let mut app_pid: u32 = 0;
        if let Some(inner) = uwp_window_of(hwnd) {
            unsafe {
                GetWindowThreadProcessId(inner, Some(&mut app_pid));
            }
        }
        if app_pid != 0 { app_pid } else { pid }
    }

    fn has_class(hwnd: HWND, class: PCWSTR) -> bool {
        let mut buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        len > 0 && buf[..len as usize] == *unsafe { class.as_wide() }
    }

    /// The app's own window. It is a child of the frame, except while the frame is minimized:
    /// then it is a window of its own with the same title.
    fn uwp_window_of(frame: HWND) -> Option<HWND> {
        if let Ok(inner) = unsafe { FindWindowExW(Some(frame), None, UWP_WINDOW, None) } {
            return Some(inner);
        }
        let mut title = [0u16; 256];
        if !unsafe { IsIconic(frame) }.as_bool()
            || unsafe { GetWindowTextW(frame, &mut title) } <= 0
        {
            return None;
        }
        unsafe { FindWindowExW(None, None, UWP_WINDOW, PCWSTR(title.as_ptr())) }.ok()
    }

    /// A frame left behind by a UWP app that was closed or is asleep: there, but not to be seen.
    fn is_hidden_uwp_frame(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        has_class(hwnd, UWP_FRAME)
            && unsafe {
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED,
                    (&mut cloaked as *mut u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            }
            .is_ok()
            && cloaked != 0
    }

    /// The Start menu's id of each Store app whose own file has neither a name nor a picture, by path.
    fn store_ids() -> &'static Mutex<HashMap<String, String>> {
        static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn remember_store_app(pid: u32, path: &str) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetApplicationUserModelId(process: HANDLE, len: *mut u32, id: *mut u16) -> i32;
        }
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return;
        };
        let mut id = [0u16; 256];
        let mut len = id.len() as u32;
        let failed = unsafe { GetApplicationUserModelId(process, &mut len, id.as_mut_ptr()) };
        let _ = unsafe { CloseHandle(process) };
        // Only a Store app has an id: the file of any other is not read.
        if failed == 0 && file_description_from_path(path).is_none() {
            let id = String::from_utf16_lossy(&id[..(len as usize).saturating_sub(1)]);
            store_ids()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(path.to_lowercase(), id);
        }
    }

    /// The app's entry in the Start menu. COM has to be on.
    fn store_item<T: Interface>(path: &str) -> Option<T> {
        let id = store_ids()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&path.trim().to_lowercase())
            .cloned()?;
        let wide: Vec<u16> = format!("shell:AppsFolder\\{id}")
            .encode_utf16()
            .chain(once(0))
            .collect();
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()
    }

    /// The name in the Start menu ("電卓", where the file is only CalculatorApp).
    fn store_app_name(path: &str) -> Option<String> {
        let _com = ShellCom::init();
        let item: IShellItem = store_item(path)?;
        let raw = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok()?;
        let name = unsafe { raw.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(raw.as_ptr() as *const c_void)) };
        name.filter(|n| !n.trim().is_empty())
    }

    fn store_app_icon_png(path: &str, size: i32) -> Option<Vec<u8>> {
        let _com = ShellCom::init();
        let item: IShellItemImageFactory = store_item(path)?;
        let bitmap = unsafe { item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY) }.ok()?;
        let _bitmap_guard = BitmapGuard(bitmap.0);
        let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        if hdc.is_null() {
            return None;
        }
        let _dc_guard = DcGuard(hdc);
        let mut pixels = read_dib_bgra(hdc, bitmap.0, size, size)?;
        for px in pixels.as_chunks_mut::<4>().0 {
            px.swap(0, 2); // BGRA -> RGBA
            // The colors come already multiplied by the alpha.
            let alpha = u32::from(px[3]);
            if alpha != 0 {
                for c in &mut px[..3] {
                    *c = (u32::from(*c) * 255 / alpha).min(255) as u8;
                }
            }
        }
        encode_rgba_png(size as u32, size as u32, &pixels)
    }

    fn is_taskbar_window(hwnd: HWND) -> bool {
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return false;
        }
        if let Ok(owner) = unsafe { GetWindow(hwnd, GW_OWNER) }
            && !owner.0.is_null()
        {
            return false;
        }
        let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        if unsafe { GetWindowTextLengthW(hwnd) } <= 0 {
            return false;
        }
        // The window inside a UWP frame stands alone while it is minimized; the frame is the one to use.
        if has_class(hwnd, UWP_WINDOW) || is_hidden_uwp_frame(hwnd) {
            return false;
        }
        let mut cls_buf = [0u16; 64];
        let cls_len = unsafe { GetClassNameW(hwnd, &mut cls_buf) };
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if matches!(
                cls.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }
        true
    }

    fn find_running_window_for_app(app_name: &str) -> Option<HWND> {
        let target = crate::config::normalize_app_id(app_name);
        if target.is_empty() {
            return None;
        }
        struct Ctx {
            target: String,
            own_pid: u32,
            found: Option<HWND>,
        }
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !is_taskbar_window(hwnd) {
                return BOOL(1);
            }
            let pid = window_pid(hwnd);
            let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
            if pid == 0 || pid == ctx.own_pid {
                return BOOL(1);
            }
            if let Some(name) = app_name_for_pid(pid)
                && crate::config::normalize_app_id(&name) == ctx.target
            {
                ctx.found = Some(hwnd);
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut ctx = Ctx {
            target,
            own_pid: std::process::id(),
            found: None,
        };
        let lparam = LPARAM(&mut ctx as *mut Ctx as isize);
        let _ = unsafe { EnumWindows(Some(enum_cb), lparam) };
        ctx.found
    }

    pub fn is_app_running(app_name: &str) -> bool {
        find_running_window_for_app(app_name).is_some()
    }

    pub fn activate_app(app_name: &str) -> Result<(), String> {
        let target = app_name.trim();
        let Some(hwnd) = find_running_window_for_app(target) else {
            return Err(tf!("実行できませんでした。{target}を起動してください"; target = target));
        };
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
        bring_to_front(hwnd);
        Ok(())
    }

    /// Windows refuses to hand the foreground to an app the user is not in, so this joins the input of the one in front.
    pub fn bring_to_front(hwnd: HWND) {
        unsafe {
            let fg = GetForegroundWindow();
            let fg_tid = if !fg.0.is_null() {
                GetWindowThreadProcessId(fg, None)
            } else {
                0
            };
            let my_tid = GetCurrentThreadId();
            let attached = fg_tid != 0
                && fg_tid != my_tid
                // Joined to an app that hangs, this one would hang too.
                && !IsHungAppWindow(fg).as_bool()
                && AttachThreadInput(my_tid, fg_tid, true).as_bool();
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            if attached {
                let _ = AttachThreadInput(my_tid, fg_tid, false);
            }
        }
    }

    pub fn query_frontmost_app() -> Option<String> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        app_name_for_pid(window_pid(hwnd))
    }

    /// The app that was used before the memo.
    pub(crate) fn query_app_before_memo() -> Option<String> {
        app_name_for_pid(window_pid(crate::memo::window_before_memo()?))
    }

    pub(crate) fn query_external_frontmost_app() -> Option<String> {
        let hwnd = crate::memo::external_foreground_window()?;
        app_name_for_pid(window_pid(hwnd))
    }

    fn visible_windows_for_pid(target_pid: u32) -> Vec<HWND> {
        struct Ctx {
            target_pid: u32,
            hwnds: Vec<HWND>,
        }
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                return BOOL(1);
            }
            let pid = window_pid(hwnd);
            let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
            if pid == ctx.target_pid {
                ctx.hwnds.push(hwnd);
            }
            BOOL(1)
        }
        let mut ctx = Ctx {
            target_pid,
            hwnds: Vec::new(),
        };
        let lparam = LPARAM(&mut ctx as *mut Ctx as isize);
        let _ = unsafe { EnumWindows(Some(enum_cb), lparam) };
        ctx.hwnds
    }

    pub fn running_apps() -> Result<Vec<AppInfo>, String> {
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !is_taskbar_window(hwnd) {
                return BOOL(1);
            }
            let pid = window_pid(hwnd);
            if pid != 0 {
                let list = unsafe { &mut *(lparam.0 as *mut Vec<u32>) };
                list.push(pid);
            }
            BOOL(1)
        }

        let mut pids: Vec<u32> = Vec::new();
        let lparam = LPARAM(&mut pids as *mut Vec<u32> as isize);
        let _ = unsafe { EnumWindows(Some(enum_cb), lparam) };

        let own_pid = std::process::id();
        let mut seen_names = HashSet::new();
        let mut out = Vec::new();
        for pid in pids {
            if pid == own_pid {
                continue;
            }
            if let Some(full) = process_image_path(pid)
                && let Some(name) = app_name_from_path(&full)
            {
                let lower = name.to_lowercase();
                if lower == "patty" || lower == "applicationframehost" || lower == "textinputhost" {
                    continue;
                }
                if seen_names.insert(lower.clone()) {
                    remember_store_app(pid, &full);
                    remember_app_path(&name, &full);
                    let label = file_description_from_path(&full).or_else(|| store_app_name(&full));
                    let icon = icon_for_exe_path(&full);
                    if icon.is_some() {
                        icon_cache()
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(format!("name:{lower}"), icon.clone());
                    }
                    out.push(AppInfo {
                        pid: pid as i32,
                        name,
                        label,
                        icon,
                    });
                }
            }
        }
        Ok(out)
    }

    pub fn app_icon(app_name: &str) -> Option<String> {
        let clean = app_name.trim();
        if clean.is_empty() {
            return None;
        }
        let key = format!("name:{}", clean.to_lowercase());
        if let Some(cached) = icon_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
            .cloned()
        {
            return cached;
        }
        if icon_missed_recently(&key) {
            return None;
        }
        let url = find_exe_for_name(clean).and_then(|path| icon_for_exe_path(&path));
        record_icon_lookup(&key, url.is_some());
        if url.is_some() {
            icon_cache()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(key, url.clone());
        }
        url
    }

    /// Detects when Windows' `SHIL_JUMBO` (256x256) canvas only holds a small icon (<=48x48)
    /// drawn in its top-left corner with the rest of the canvas transparent.
    fn is_small_icon_in_jumbo(w: u32, h: u32, rgba: &[u8]) -> bool {
        if w < 128 || h < 128 {
            return false;
        }
        let corner = 56u32.min(w).min(h);
        for y in 0..h {
            for x in 0..w {
                if x < corner && y < corner {
                    continue;
                }
                let idx = ((y * w + x) * 4 + 3) as usize;
                if rgba.get(idx).copied().unwrap_or(0) != 0 {
                    return false;
                }
            }
        }
        true
    }

    fn image_list_icon_rgba(i_icon: i32, shil: i32) -> Option<(u32, u32, Vec<u8>)> {
        // IID_IImageList = {46EB5926-582E-4017-9FDF-E8998DAA0950}
        const IID_IIMAGELIST: [u8; 16] = [
            0x26, 0x59, 0xeb, 0x46, 0x2e, 0x58, 0x17, 0x40, 0x9f, 0xdf, 0xe8, 0x99, 0x8d, 0xaa,
            0x09, 0x50,
        ];
        const ILD_TRANSPARENT: u32 = 0x0000_0001;

        let mut list_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { SHGetImageList(shil, &IID_IIMAGELIST, &mut list_ptr) };
        if hr < 0 || list_ptr.is_null() {
            return None;
        }
        struct ComRelease(*mut c_void);
        impl Drop for ComRelease {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        let vtbl = *(self.0 as *const *const *const c_void);
                        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                            std::mem::transmute(*vtbl.add(2));
                        release(self.0);
                    }
                }
            }
        }
        let _guard = ComRelease(list_ptr);
        let mut hicon: *mut c_void = std::ptr::null_mut();
        let hr_icon = unsafe {
            let vtbl = *(list_ptr as *const *const *const c_void);
            // IImageList::GetIcon is vtable index 10 (IUnknown 0..2 + 7 methods before GetIcon).
            let get_icon: unsafe extern "system" fn(
                *mut c_void,
                i32,
                u32,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(*vtbl.add(10));
            get_icon(list_ptr, i_icon, ILD_TRANSPARENT, &mut hicon)
        };
        if hr_icon < 0 || hicon.is_null() {
            return None;
        }
        let _icon_guard = IconGuard(hicon);
        extract_hicon_rgba(hicon)
    }

    /// Extracts up to a 256px PNG for a Windows app name or `.exe` path via `SHIL_JUMBO`,
    /// falling back to `SHIL_EXTRALARGE` (48px) and `SHGFI_LARGEICON` (32px) for apps that
    /// only provide smaller icons.
    pub fn app_icon_png_256(target: &str) -> Result<Vec<u8>, String> {
        const SHGFI_SYSICONINDEX: u32 = 0x0000_4000;
        const SHIL_EXTRALARGE: i32 = 0x2;
        const SHIL_JUMBO: i32 = 0x4;

        let _com = ShellCom::init();
        let clean = target.trim();
        if clean.is_empty() {
            return Err(t("アプリケーションが指定されていません").into());
        }
        let exe_path = if std::path::Path::new(clean).exists() {
            clean.to_string()
        } else {
            find_exe_for_name(clean).ok_or_else(
                || tf!("アプリケーションが見つかりませんでした ({clean})"; clean = clean),
            )?
        };
        if let Some(png) = store_app_icon_png(&exe_path, 256) {
            return Ok(png);
        }
        let wide: Vec<u16> = exe_path.encode_utf16().chain(once(0)).collect();

        // 1. Try SHIL_JUMBO (256x256) and SHIL_EXTRALARGE (48x48) via system image list.
        let mut shfi = ShFileInfoW {
            hicon: std::ptr::null_mut(),
            i_icon: 0,
            dw_attributes: 0,
            sz_display_name: [0; 260],
            sz_type_name: [0; 80],
        };
        let ok = unsafe {
            SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut shfi,
                std::mem::size_of::<ShFileInfoW>() as u32,
                SHGFI_SYSICONINDEX,
            )
        };
        if ok != 0 {
            if let Some((w, h, rgba)) = image_list_icon_rgba(shfi.i_icon, SHIL_JUMBO)
                && !is_small_icon_in_jumbo(w, h, &rgba)
                && let Some(png) = encode_rgba_png(w, h, &rgba)
            {
                return Ok(png);
            }
            if let Some((w, h, rgba)) = image_list_icon_rgba(shfi.i_icon, SHIL_EXTRALARGE)
                && let Some(png) = encode_rgba_png(w, h, &rgba)
            {
                return Ok(png);
            }
        }

        // 2. Fallback to standard 32x32 SHGFI_LARGEICON.
        let mut shfi_fb = ShFileInfoW {
            hicon: std::ptr::null_mut(),
            i_icon: 0,
            dw_attributes: 0,
            sz_display_name: [0; 260],
            sz_type_name: [0; 80],
        };
        let ok_fb = unsafe {
            SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut shfi_fb,
                std::mem::size_of::<ShFileInfoW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        let _icon_guard = IconGuard(shfi_fb.hicon);
        if ok_fb != 0
            && !shfi_fb.hicon.is_null()
            && let Some((w, h, rgba)) = extract_hicon_rgba(shfi_fb.hicon)
            && let Some(png) = encode_rgba_png(w, h, &rgba)
        {
            return Ok(png);
        }
        Err(tf!("アプリケーションのアイコンを取得できませんでした ({clean})"; clean = clean))
    }

    /// 1. Fast non-intrusive Win32 `HMENU` reader (works for standard Win32 menu bars without opening popups).
    fn read_win32_hmenu(hmenu: HMENU, depth: usize) -> Vec<MenuNode> {
        if hmenu.0.is_null() || depth > MENU_DEPTH_MAX {
            return vec![];
        }
        let count = unsafe { GetMenuItemCount(Some(hmenu)) };
        if count <= 0 {
            return vec![];
        }
        let mut nodes = Vec::new();
        for i in 0..count {
            let pos = i as u32;
            let state = unsafe { GetMenuState(hmenu, pos, MF_BYPOSITION) };
            // For MF_POPUP items, the high byte holds the submenu item count, which can overlap MF_SEPARATOR (0x0800).
            let is_popup = (state & MF_POPUP.0) != 0;
            if state == u32::MAX || (!is_popup && (state & MF_SEPARATOR.0) != 0) {
                continue;
            }
            let mut buf = [0u16; 256];
            let len = unsafe { GetMenuStringW(hmenu, pos, Some(&mut buf), MF_BYPOSITION) };
            if len <= 0 {
                continue;
            }
            let raw_title = String::from_utf16_lossy(&buf[..len as usize]);
            let title = clean_win_menu_title(&raw_title);
            if title.is_empty() {
                continue;
            }
            let enabled = (state & (MF_DISABLED.0 | MF_GRAYED.0)) == 0;
            let children = if depth < MENU_DEPTH_MAX {
                let sub = unsafe { GetSubMenu(hmenu, i) };
                if !sub.0.is_null() {
                    read_win32_hmenu(sub, depth + 1)
                } else {
                    vec![]
                }
            } else {
                vec![]
            };
            nodes.push(MenuNode {
                title,
                enabled,
                children,
            });
        }
        nodes
    }

    // ---- 2. UI Automation menu reader (for Qt / WPF / WinUI / custom menu bars) ----

    pub(crate) fn collect_elements(arr: IUIAutomationElementArray) -> Vec<IUIAutomationElement> {
        let count = unsafe { arr.Length() }.unwrap_or(0);
        let mut out = Vec::with_capacity(count.max(0) as usize);
        for i in 0..count {
            if let Ok(el) = unsafe { arr.GetElement(i) } {
                out.push(el);
            }
        }
        out
    }

    pub(crate) fn control_type_condition(
        uia: &IUIAutomation,
        control_type: i32,
    ) -> Result<IUIAutomationCondition, String> {
        unsafe {
            uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(control_type))
        }
        .map_err(crate::sender::uia_failed)
    }

    fn element_runtime_id(el: &IUIAutomationElement) -> Option<Vec<i32>> {
        let sa = unsafe { el.GetRuntimeId() }.ok()?;
        if sa.is_null() {
            return None;
        }
        unsafe {
            let lbound = windows::Win32::System::Ole::SafeArrayGetLBound(sa, 1).unwrap_or(0);
            let ubound = windows::Win32::System::Ole::SafeArrayGetUBound(sa, 1).unwrap_or(-1);
            let mut out = Vec::new();
            for i in lbound..=ubound {
                let mut val = 0i32;
                if windows::Win32::System::Ole::SafeArrayGetElement(
                    sa,
                    &i,
                    &mut val as *mut i32 as *mut c_void,
                )
                .is_ok()
                {
                    out.push(val);
                }
            }
            let _ = windows::Win32::System::Ole::SafeArrayDestroy(sa);
            Some(out)
        }
    }

    pub(crate) fn snapshot_open_menus(
        uia: &IUIAutomation,
        window: &IUIAutomationElement,
        menu_cond: &IUIAutomationCondition,
    ) -> HashSet<Vec<i32>> {
        let mut ids = HashSet::new();
        let win_menus = unsafe { window.FindAll(TreeScope_Subtree, menu_cond) }
            .map(collect_elements)
            .unwrap_or_default();
        for m in &win_menus {
            if let Some(id) = element_runtime_id(m) {
                ids.insert(id);
            }
        }
        if let Ok(root) = unsafe { uia.GetRootElement() } {
            let popups = unsafe { root.FindAll(TreeScope_Children, menu_cond) }
                .map(collect_elements)
                .unwrap_or_default();
            for m in &popups {
                if let Some(id) = element_runtime_id(m) {
                    ids.insert(id);
                }
            }
        }
        ids
    }

    /// Finds the MenuItems of an expanded submenu in priority order:
    /// 1. `Menu` controls directly under `item` (`TreeScope_Children`)
    /// 2. Newly opened `Menu` controls inside `window` (`TreeScope_Subtree`, e.g. WinUI 3 `Popup` -> `MenuFlyout`)
    /// 3. Newly opened top-level popup `Menu` controls under the desktop root (`#32768`)
    ///
    /// Retries every 25 ms up to 16 times (~400 ms) until items appear.
    pub(crate) fn find_submenu_items(
        uia: &IUIAutomation,
        window: &IUIAutomationElement,
        item: &IUIAutomationElement,
        menu_cond: &IUIAutomationCondition,
        item_cond: &IUIAutomationCondition,
        ignore_menus: &HashSet<Vec<i32>>,
    ) -> Vec<IUIAutomationElement> {
        const RETRIES: usize = 16;
        const INTERVAL: Duration = Duration::from_millis(25);

        let is_ignored = |m: &IUIAutomationElement| -> bool {
            if ignore_menus.is_empty() {
                return false;
            }
            element_runtime_id(m)
                .map(|id| ignore_menus.contains(&id))
                .unwrap_or(false)
        };

        for attempt in 0..=RETRIES {
            // 1. Menu controls directly under `item`.
            let child_menus = unsafe { item.FindAll(TreeScope_Children, menu_cond) }
                .map(collect_elements)
                .unwrap_or_default();
            let from_item: Vec<IUIAutomationElement> = child_menus
                .iter()
                .flat_map(|m| {
                    unsafe { m.FindAll(TreeScope_Children, item_cond) }
                        .map(collect_elements)
                        .unwrap_or_default()
                })
                .collect();
            if !from_item.is_empty() {
                return from_item;
            }

            // 2. Menu controls inside the window subtree (WinUI 3 MenuFlyout inside Popup).
            let win_menus = unsafe { window.FindAll(TreeScope_Subtree, menu_cond) }
                .map(collect_elements)
                .unwrap_or_default();
            for m in win_menus.iter().rev() {
                if is_ignored(m) {
                    continue;
                }
                let items = unsafe { m.FindAll(TreeScope_Children, item_cond) }
                    .map(collect_elements)
                    .unwrap_or_default();
                if !items.is_empty() {
                    return items;
                }
            }

            // 3. Top-level popup Menu controls under the desktop root (#32768).
            if let Ok(root) = unsafe { uia.GetRootElement() } {
                let popup_menus = unsafe { root.FindAll(TreeScope_Children, menu_cond) }
                    .map(collect_elements)
                    .unwrap_or_default();
                for m in popup_menus.iter().rev() {
                    if is_ignored(m) {
                        continue;
                    }
                    let items = unsafe { m.FindAll(TreeScope_Children, item_cond) }
                        .map(collect_elements)
                        .unwrap_or_default();
                    if !items.is_empty() {
                        return items;
                    }
                }
            }

            if attempt < RETRIES {
                thread::sleep(INTERVAL);
            }
        }
        vec![]
    }

    fn read_uia_children(
        uia: &IUIAutomation,
        window: &IUIAutomationElement,
        item: &IUIAutomationElement,
        menu_cond: &IUIAutomationCondition,
        item_cond: &IUIAutomationCondition,
        next_depth: usize,
    ) -> Vec<MenuNode> {
        // First check if `item` already exposes child MenuItems or a child Menu without expanding.
        let direct_items = unsafe { item.FindAll(TreeScope_Children, item_cond) }
            .map(collect_elements)
            .unwrap_or_default();
        if !direct_items.is_empty() {
            return read_uia_items(uia, window, direct_items, menu_cond, item_cond, next_depth);
        }
        let child_menus = unsafe { item.FindAll(TreeScope_Children, menu_cond) }
            .map(collect_elements)
            .unwrap_or_default();
        let from_child_menu: Vec<IUIAutomationElement> = child_menus
            .iter()
            .flat_map(|m| {
                unsafe { m.FindAll(TreeScope_Children, item_cond) }
                    .map(collect_elements)
                    .unwrap_or_default()
            })
            .collect();
        if !from_child_menu.is_empty() {
            return read_uia_items(
                uia,
                window,
                from_child_menu,
                menu_cond,
                item_cond,
                next_depth,
            );
        }

        // Only expand items that are actually collapsed (skip LeafNode and already-expanded items).
        let Ok(pat) = (unsafe {
            item.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            )
        }) else {
            return vec![];
        };
        if unsafe { pat.CurrentExpandCollapseState() } != Ok(ExpandCollapseState_Collapsed) {
            return vec![];
        }
        let existing_menus = snapshot_open_menus(uia, window, menu_cond);
        if unsafe { pat.Expand() }.is_err() {
            return vec![];
        }

        let sub = find_submenu_items(uia, window, item, menu_cond, item_cond, &existing_menus);
        let nodes = if sub.is_empty() {
            vec![]
        } else {
            read_uia_items(uia, window, sub, menu_cond, item_cond, next_depth)
        };

        if unsafe { pat.CurrentExpandCollapseState() } == Ok(ExpandCollapseState_Expanded) {
            let _ = unsafe { pat.Collapse() };
        }
        nodes
    }

    fn read_uia_items(
        uia: &IUIAutomation,
        window: &IUIAutomationElement,
        items: Vec<IUIAutomationElement>,
        menu_cond: &IUIAutomationCondition,
        item_cond: &IUIAutomationCondition,
        depth: usize,
    ) -> Vec<MenuNode> {
        if depth > MENU_DEPTH_MAX {
            return vec![];
        }
        let mut nodes = Vec::new();
        for el in items {
            let ctrl_type = unsafe { el.CurrentControlType() }.map(|c| c.0).unwrap_or(0);
            if ctrl_type == UIA_SeparatorControlTypeId.0 {
                continue;
            }
            let raw_name = unsafe { el.CurrentName() }
                .map(|s| s.to_string())
                .unwrap_or_default();
            let title = clean_win_menu_title(&raw_name);
            if title.is_empty() {
                continue;
            }
            if depth == 1 && (title.eq_ignore_ascii_case("system") || title == "システム") {
                continue;
            }
            let enabled = unsafe { el.CurrentIsEnabled() }
                .map(|b| b.as_bool())
                .unwrap_or(true);
            let children = if depth < MENU_DEPTH_MAX {
                read_uia_children(uia, window, &el, menu_cond, item_cond, depth + 1)
            } else {
                vec![]
            };
            nodes.push(MenuNode {
                title,
                enabled,
                children,
            });
        }
        nodes
    }

    fn read_uia_menubar_for_hwnd(uia: &IUIAutomation, hwnd: HWND) -> Result<Vec<MenuNode>, String> {
        let window = unsafe { uia.ElementFromHandle(hwnd) }
            .map_err(|e| tf!("ウィンドウを取得できませんでした ({e})"; e = e))?;
        let bar_cond = control_type_condition(uia, UIA_MenuBarControlTypeId.0)?;
        let menu_cond = control_type_condition(uia, UIA_MenuControlTypeId.0)?;
        let item_cond = control_type_condition(uia, UIA_MenuItemControlTypeId.0)?;

        let bars = unsafe { window.FindAll(TreeScope_Subtree, &bar_cond) }
            .map(collect_elements)
            .unwrap_or_default();
        if bars.is_empty() {
            return Ok(vec![]);
        }
        let top_items: Vec<IUIAutomationElement> = bars
            .iter()
            .filter(|b| {
                let name = unsafe { b.CurrentName() }
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                !name.eq_ignore_ascii_case("system") && name != "システム"
            })
            .flat_map(|b| {
                unsafe { b.FindAll(TreeScope_Children, &item_cond) }
                    .map(collect_elements)
                    .unwrap_or_default()
            })
            .collect();
        Ok(read_uia_items(
            uia, &window, top_items, &menu_cond, &item_cond, 1,
        ))
    }

    pub fn app_menus(pid: i32) -> Result<Vec<MenuNode>, String> {
        if pid <= 0 {
            return Err(t("アプリケーションが指定されていません").into());
        }
        let hwnds = visible_windows_for_pid(pid as u32);
        if hwnds.is_empty() {
            return Err(
                t("このアプリケーションのウィンドウが見つかりません。アプリケーションが起動しているか確認してください")
                    .into(),
            );
        }

        // 1. Try standard Win32 HMENU first on each visible top-level window of the process.
        for &hwnd in &hwnds {
            let hmenu = unsafe { GetMenu(hwnd) };
            if !hmenu.0.is_null() {
                let raw = read_win32_hmenu(hmenu, 1);
                let cleaned = clean_menu_tree(raw, 1, MENU_DEPTH_MAX);
                if !cleaned.is_empty() {
                    return Ok(cleaned);
                }
            }
        }

        // 2. Fall back to UI Automation for modern / custom menu bars (Qt, WPF, WinUI, etc.).
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let uia: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                .map_err(crate::sender::uia_failed)?;

        for &hwnd in &hwnds {
            if let Ok(raw) = read_uia_menubar_for_hwnd(&uia, hwnd) {
                let cleaned = clean_menu_tree(raw, 1, MENU_DEPTH_MAX);
                if !cleaned.is_empty() {
                    return Ok(cleaned);
                }
            }
        }

        Err(t("このアプリケーションのメニュー項目を取得できませんでした").into())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::*;

    const NOT_YET: &str = "このOSではまだ一覧から選択できません";

    pub fn is_app_running(_app_name: &str) -> bool {
        false
    }

    pub fn activate_app(_app_name: &str) -> Result<(), String> {
        Err(t(NOT_YET).into())
    }

    pub fn query_frontmost_app() -> Option<String> {
        None
    }

    pub fn app_icon(_app_name: &str) -> Option<String> {
        None
    }

    pub fn app_icon_png_256(_target: &str) -> Result<Vec<u8>, String> {
        Err(t(NOT_YET).into())
    }

    pub fn running_apps() -> Result<Vec<AppInfo>, String> {
        Err(t(NOT_YET).into())
    }

    pub fn app_menus(_pid: i32) -> Result<Vec<MenuNode>, String> {
        Err(t(NOT_YET).into())
    }
}

#[cfg(target_os = "windows")]
pub(crate) use imp::bring_to_front;
pub use imp::{activate_app, app_icon, app_icon_png_256, app_menus, is_app_running, running_apps};

/// The current frontmost application, asked from the OS right now (without the 150 ms cache).
pub fn frontmost_app_now() -> Option<String> {
    imp::query_frontmost_app()
}

/// The app whose actions the buttons run. That is the one in front, except that the memo leaves the app it is
/// used next to in its place. On macOS the system does that by itself.
pub fn app_in_use() -> Option<String> {
    #[cfg(target_os = "windows")]
    if crate::memo::is_in_front() {
        return imp::query_app_before_memo();
    }
    frontmost_app()
}

/// `app_in_use`, asked from the OS right now (without the 150 ms cache).
pub fn app_in_use_now() -> Option<String> {
    #[cfg(target_os = "windows")]
    if crate::memo::is_in_front() {
        return imp::query_app_before_memo();
    }
    frontmost_app_now()
}

/// Checks the current frontmost application directly (without the 150 ms cache).
pub fn is_frontmost_app(app_name: &str) -> bool {
    let target = crate::config::normalize_app_id(app_name);
    if target.is_empty() {
        return false;
    }
    app_in_use_now().is_some_and(|cur| crate::config::normalize_app_id(&cur) == target)
}

#[cfg(target_os = "windows")]
pub(crate) use imp::{
    collect_elements, control_type_condition, find_submenu_items, query_external_frontmost_app,
    snapshot_open_menus,
};

/// Returns the matching key (macOS display name / Windows executable stem) of the current
/// frontmost application, cached for 150 ms so rapid knob turns or chorded presses do not query
/// the OS on every detent.
pub fn frontmost_app() -> Option<String> {
    type FrontmostCache = std::sync::Mutex<Option<(std::time::Instant, Option<String>)>>;
    static CACHE: std::sync::OnceLock<FrontmostCache> = std::sync::OnceLock::new();
    const TTL: std::time::Duration = std::time::Duration::from_millis(150);

    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    let now = std::time::Instant::now();
    if let Some((at, ref cached)) = *cache.lock().unwrap_or_else(|p| p.into_inner())
        && now.saturating_duration_since(at) < TTL
    {
        return cached.clone();
    }
    let fresh = imp::query_frontmost_app();
    *cache.lock().unwrap_or_else(|p| p.into_inner()) = Some((now, fresh.clone()));
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MENU_DEPTH_MAX;

    #[test]
    fn parses_lsappinfo_in_front_order_and_excludes_self_and_background() {
        let meta = r#"
    sessionID=100025
    bringForwardOrder = "メモ" ASN:0x0-0x8f08f:  "Patty" ASN:0x0-0x99999:  "Finder" ASN:0x0-0x10010:  
"#;
        let list = r#"
 1) "loginwindow" ASN:0x0-0x2002: 
    bundleID="com.apple.loginwindow"
    pid = 429 type="UIElement" flavor=3
11) "Finder" ASN:0x0-0x10010: 
    bundleID="com.apple.finder"
    pid = 660 type="Foreground" flavor=3
12) "メモ" ASN:0x0-0x8f08f: 
    bundleID="com.apple.Notes"
    pid = 1234 type="Foreground" flavor=3
13) "Patty" ASN:0x0-0x99999: 
    bundleID="com.patty.app"
    pid = 5555 type="Foreground" flavor=3
14) "SelfProc" ASN:0x0-0x77777: 
    bundleID="com.example.self"
    pid = 9999 type="Foreground" flavor=3
"#;
        let apps = parse_lsappinfo(meta, list, 9999);
        assert_eq!(
            apps,
            vec![
                AppInfo {
                    pid: 1234,
                    name: "メモ".into(),
                    label: None,
                    icon: None,
                },
                AppInfo {
                    pid: 660,
                    name: "Finder".into(),
                    label: None,
                    icon: None,
                },
            ]
        );
        assert_eq!(crate::icons::base64_encode(b"Patty"), "UGF0dHk=");
    }

    #[test]
    fn cleans_apple_menu_separators_and_limits_depth() {
        let raw = vec![
            MenuNode {
                title: "Apple".into(),
                enabled: true,
                children: vec![MenuNode {
                    title: "この Mac について".into(),
                    enabled: true,
                    children: vec![],
                }],
            },
            MenuNode {
                title: "ファイル".into(),
                enabled: true,
                children: vec![
                    MenuNode {
                        title: "新規".into(),
                        enabled: true,
                        children: vec![],
                    },
                    MenuNode {
                        title: "".into(),
                        enabled: false,
                        children: vec![],
                    },
                    MenuNode {
                        title: "保存".into(),
                        enabled: false,
                        children: vec![],
                    },
                ],
            },
        ];
        let cleaned = clean_menu_tree(raw, 1, MENU_DEPTH_MAX);
        assert_eq!(cleaned.len(), 1);
        assert_eq!(cleaned[0].title, "ファイル");
        assert_eq!(cleaned[0].children.len(), 2);
        assert_eq!(cleaned[0].children[0].title, "新規");
        assert!(cleaned[0].children[0].enabled);
        assert_eq!(cleaned[0].children[1].title, "保存");
        assert!(!cleaned[0].children[1].enabled);

        // Depth limit check (max_depth = 2 truncates level 3 children).
        let deep = vec![MenuNode {
            title: "レイヤー".into(),
            enabled: true,
            children: vec![MenuNode {
                title: "新規レイヤー".into(),
                enabled: true,
                children: vec![MenuNode {
                    title: "ラスターレイヤー".into(),
                    enabled: true,
                    children: vec![],
                }],
            }],
        }];
        let limited = clean_menu_tree(deep, 1, 2);
        assert_eq!(limited[0].children[0].title, "新規レイヤー");
        assert!(limited[0].children[0].children.is_empty());
    }

    #[test]
    fn extracts_app_names_from_paths_and_lsappinfo_front() {
        assert_eq!(
            app_name_from_path("/Applications/CLIP STUDIO 1.5/App/CLIP STUDIO PAINT.app"),
            Some("CLIP STUDIO PAINT".into())
        );
        assert_eq!(
            app_name_from_path(r"C:\Program Files\Adobe\Adobe Photoshop 2026\Photoshop.exe"),
            Some("Photoshop".into())
        );
        assert_eq!(
            parse_lsappinfo_front_name("\"LSDisplayName\"=\"Finder\"\n"),
            Some("Finder".into())
        );
        assert_eq!(clean_win_menu_title("ファイル(&F)"), "ファイル");
        assert_eq!(
            clean_win_menu_title("新規レイヤー（&N）...\tCtrl+Shift+N"),
            "新規レイヤー..."
        );
        assert_eq!(clean_win_menu_title("&Save && Exit"), "Save & Exit");
    }

    #[test]
    fn windows_profile_matching_uses_executable_stem_not_file_description() {
        use crate::config::{Config, Profile};
        use std::collections::BTreeMap;

        // Even when FileDescription carries a yearly product version ("Adobe Photoshop 2026"),
        // the profile matching key stays the executable stem ("Photoshop").
        let stem_2026 =
            app_name_from_path(r"C:\Program Files\Adobe\Adobe Photoshop 2026\Photoshop.exe")
                .unwrap();
        let stem_2027 =
            app_name_from_path(r"C:\Program Files\Adobe\Adobe Photoshop 2027\Photoshop.exe")
                .unwrap();
        assert_eq!(stem_2026, "Photoshop");
        assert_eq!(stem_2027, "Photoshop");

        let info = AppInfo {
            pid: 42,
            name: stem_2026.clone(),
            label: Some("Adobe Photoshop 2026".into()),
            icon: None,
        };
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["name"], "Photoshop");
        assert_eq!(json["label"], "Adobe Photoshop 2026");

        let mut cfg = Config::default();
        cfg.profiles.push(Profile {
            id: "app:photoshop".into(),
            name: "Adobe Photoshop 2026".into(),
            app: Some(info.name.clone()),
            bindings: BTreeMap::new(),
            action_sets: Default::default(),
        });
        // Matching against the stem returned by frontmost_app() succeeds across versions.
        let matched = cfg.profile_for_app(&stem_2027).unwrap();
        assert_eq!(matched.id, "app:photoshop");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn encodes_and_decodes_rgba_png_round_trip() {
        let rgba: Vec<u8> = vec![
            255, 0, 0, 255, // red
            0, 255, 0, 128, // semi-transparent green
            0, 0, 255, 255, // blue
            255, 255, 0, 0, // transparent yellow
        ];
        let png_bytes = imp::encode_rgba_png(2, 2, &rgba).expect("PNG encode failed");
        let decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
        let mut reader = decoder.read_info().expect("PNG decode header failed");
        let mut decoded = vec![0u8; reader.output_buffer_size().unwrap()];
        let info = reader
            .next_frame(&mut decoded)
            .expect("PNG decode frame failed");
        assert_eq!(info.width, 2);
        assert_eq!(info.height, 2);
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(&decoded[..info.buffer_size()], rgba.as_slice());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn app_icon_finds_localized_name_without_the_app_running() {
        // Notes.app shows as "メモ" in Japanese and "Notes" in English; take the name Spotlight
        // has for it (the user's language) and resolve it by file system, not the running apps.
        let out = std::process::Command::new("/usr/bin/mdls")
            .args([
                "-raw",
                "-name",
                "kMDItemDisplayName",
                "/System/Applications/Notes.app",
            ])
            .output()
            .expect("mdls");
        let raw = String::from_utf8_lossy(&out.stdout).to_string();
        let name = raw.trim().trim_end_matches(".app").to_string();
        assert!(
            !name.is_empty() && name != "(null)",
            "no display name: {raw:?}"
        );
        assert!(app_icon(&name).is_some(), "no icon for {name:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn nsworkspace_extracts_icons_and_frontmost_app_in_process() {
        let t0 = std::time::Instant::now();
        let finder_icon = app_icon("Finder");
        let csp_icon = app_icon("CLIP STUDIO PAINT");
        let ps_icon = app_icon("Adobe Photoshop 2026");
        let front = frontmost_app();
        println!(
            "NSWorkspace icon & frontmost in {:?}: front={:?}, finder={}, csp={}, ps={}",
            t0.elapsed(),
            front,
            finder_icon.as_deref().map(str::len).unwrap_or(0),
            csp_icon.as_deref().map(str::len).unwrap_or(0),
            ps_icon.as_deref().map(str::len).unwrap_or(0),
        );
        assert!(
            finder_icon
                .as_deref()
                .unwrap_or("")
                .starts_with("data:image/png;base64,")
        );
        assert!(
            csp_icon
                .as_deref()
                .unwrap_or("")
                .starts_with("data:image/png;base64,")
        );
        assert!(
            ps_icon
                .as_deref()
                .unwrap_or("")
                .starts_with("data:image/png;base64,")
        );
        assert!(front.is_some());
    }
}
