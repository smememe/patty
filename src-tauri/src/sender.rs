//! Talks to the system: posts keys, clicks and text, and presses menu items.
//! macOS: CGEvent and the Accessibility API (both need the Accessibility permission).
//! Windows: SendInput and UI Automation.

use crate::config::{MediaKey, MouseButton};
use crate::engine::KeyEvent;
use crate::i18n::t;
use crate::keymap::Modifier;
use crate::tf;

/// Marks events posted by Patty (for the modifier tap that comes later).
pub const OWN_EVENT_MARK: i64 = 0x5044_4B59; // "PDKY"

/// Keeps `modtap::set_held` and the events that go with it in one order across threads. Take it while
/// holding the runtime's lock, or without that lock at all; never the other way round.
pub static SEND_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Filters Windows `SendInput` key events so releasing a modifier used by a tapped shortcut
/// (e.g. `Ctrl+Z`) does not release a modifier that is still held down by another hold action.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn filter_windows_events(events: &[KeyEvent], also_held: &[Modifier]) -> Vec<KeyEvent> {
    if also_held.is_empty() {
        return events.to_vec();
    }
    events
        .iter()
        .filter(|e| {
            !(!e.down && e.modifier_key && also_held.iter().any(|m| m.mac_code() == e.code))
        })
        .cloned()
        .collect()
}

/// A Windows key as it was sent: virtual key, scan code, extended.
pub type WinInput = (u16, u16, bool);

/// What `SendInput` still has down. A key goes up as the key that went down, even if the keyboard
/// layout changed in between, and a key-up Windows refused (a window run as administrator is in
/// front) is owed until it gets through.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Default)]
pub struct SentKeys {
    down: std::collections::BTreeMap<u16, WinInput>,
    owed: std::collections::BTreeSet<u16>,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
impl SentKeys {
    /// Inputs to send, as (key code, input, down): the key-ups owed, then `events`.
    pub fn plan(
        &self,
        events: &[KeyEvent],
        mut resolve: impl FnMut(u16) -> Result<WinInput, String>,
    ) -> Result<Vec<(u16, WinInput, bool)>, String> {
        let mut out: Vec<(u16, WinInput, bool)> = self
            .owed
            .iter()
            .filter(|code| !events.iter().any(|e| e.code == **code))
            .filter_map(|code| Some((*code, *self.down.get(code)?, false)))
            .collect();
        for e in events {
            let known = out
                .iter()
                .rev()
                .find(|(code, _, down)| *code == e.code && *down)
                .map(|(_, input, _)| *input)
                .or_else(|| self.down.get(&e.code).copied());
            let input = match known {
                Some(input) => input,
                None => match resolve(e.code) {
                    Ok(input) => input,
                    // It never went down. The other key-ups must still go out.
                    Err(_) if !e.down => continue,
                    Err(e) => return Err(e),
                },
            };
            out.push((e.code, input, e.down));
        }
        Ok(out)
    }

    /// `sent`: how many of `plan` Windows took, from the front.
    pub fn done(&mut self, plan: &[(u16, WinInput, bool)], sent: usize) {
        for (i, (code, input, down)) in plan.iter().enumerate() {
            match (i < sent, down) {
                (true, true) => {
                    self.down.insert(*code, *input);
                    self.owed.remove(code);
                }
                (true, false) => {
                    self.down.remove(code);
                    self.owed.remove(code);
                }
                (false, false) if self.down.contains_key(code) => {
                    self.owed.insert(*code);
                }
                (false, _) => {}
            }
        }
    }

    pub fn owes(&self) -> bool {
        !self.owed.is_empty()
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
const KEY_FAILED: &str = "キーを送信できませんでした";
#[cfg(any(target_os = "macos", target_os = "windows"))]
const TEXT_FAILED: &str = "テキストを送信できませんでした";
#[cfg(any(target_os = "macos", target_os = "windows"))]
const CLICK_FAILED: &str = "クリックを送信できませんでした";
#[cfg(any(target_os = "macos", target_os = "windows"))]
const POSITION_FAILED: &str = "カーソル位置を取得できませんでした";

/// A menu item that was found but offers no way to run it from outside.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const MENU_NOT_PRESSABLE: &str = "このメニュー項目は、Pattyから実行できません";

/// What to tell when macOS answers `code` (AXError) to pressing a menu item of `app`. Only what the code says for sure is named; the others keep their number.
#[cfg(any(target_os = "macos", test))]
fn menu_press_error(code: i32, app: &str) -> String {
    let app = if app.is_empty() {
        t("アプリケーション")
    } else {
        app
    };
    match code {
        // No answer in time: an item that opens a dialog may have run all the same.
        -25204 => tf!("{app}から応答がありません"; app = app),
        -25206 => t(MENU_NOT_PRESSABLE).into(),
        -25211 => t(MENU_NOT_TRUSTED).into(),
        // The item is gone since it was found.
        -25202 => t("メニューを実行できませんでした。もう一度お試しください").into(),
        -25208 => tf!("{app}は、Pattyからのメニューの実行に対応していません"; app = app),
        _ => tf!("メニューを実行できませんでした ({code})"; code = code),
    }
}

#[cfg(any(target_os = "macos", test))]
const MENU_NOT_TRUSTED: &str =
    "「アクセシビリティ」の許可がないため、メニューを実行できませんでした";

/// Tells the developer what went wrong with UI Automation, and the user what to do.
#[cfg(target_os = "windows")]
pub(crate) fn uia_failed(e: windows::core::Error) -> String {
    eprintln!("Patty: UI Automation: {e}");
    t("メニュー項目を取得できませんでした。Pattyを再起動してください").into()
}

/// Menu titles compare without case, surrounding spaces and a trailing "…" / "...".
pub fn menu_title_matches(actual: &str, wanted: &str) -> bool {
    fn norm(s: &str) -> String {
        s.trim()
            .trim_end_matches('…')
            .trim_end_matches("...")
            .trim()
            .to_lowercase()
    }
    norm(actual) == norm(wanted)
}

/// Splits `text` into UTF-16 slices of at most `max_units` code units without splitting surrogate pairs.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub fn utf16_chunks(text: &str, max_units: usize) -> Vec<Vec<u16>> {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() || max_units == 0 {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut i = 0;
    while i < units.len() {
        let mut end = (i + max_units).min(units.len());
        if end < units.len()
            && end > i + 1
            && (0xD800..=0xDBFF).contains(&units[end - 1])
            && (0xDC00..=0xDFFF).contains(&units[end])
        {
            end -= 1;
        }
        chunks.push(units[i..end].to_vec());
        i = end;
    }
    chunks
}

/// Opens an application, file or folder like a double-click (`open` on macOS, `ShellExecuteW` on Windows).
pub fn open_target(target: &str) -> Result<(), String> {
    let target = target.trim();
    if !crate::config::is_absolute_target(target) {
        return Err(t("開くアプリケーションかファイルは絶対パスで指定してください").into());
    }
    let path = std::path::Path::new(target);
    if !path.exists() {
        return Err(tf!("見つかりません: {target}"; target = target));
    }
    launch(target)
}

/// Opens an http/https URL in the default browser without going through a shell.
/// Re-validates the URL right before launching.
pub fn open_url(url: &str) -> Result<(), String> {
    crate::config::validate_action_url(url)?;
    launch(url)
}

fn launch(target: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        open_target_windows(target)
    }
    #[cfg(not(target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("/usr/bin/open")
            .arg("--")
            .arg(target)
            .status();
        #[cfg(not(target_os = "macos"))]
        let status = std::process::Command::new("xdg-open").arg(target).status();
        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(tf!("開けませんでした ({target}, 終了コード{s})"; target = target, s = s)),
            Err(e) => Err(tf!("開けませんでした ({target}): {e}"; target = target, e = e)),
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn open_target_windows(target: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use std::iter::once;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    const SW_SHOWNORMAL: i32 = 1;
    let op: Vec<u16> = "open".encode_utf16().chain(once(0)).collect();
    let file: Vec<u16> = target.encode_utf16().chain(once(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if res > 32 {
        Ok(())
    } else {
        Err(tf!("開けませんでした ({target}, コード{res})"; target = target, res = res))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::thread;
    use std::time::Duration;

    use core_foundation::array::{CFArray, CFArrayRef};
    use core_foundation::base::{CFRetain, CFType, CFTypeRef, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::string::{CFString, CFStringRef};
    use core_graphics::event::{
        CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, EventField,
    };
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use core_graphics::geometry::CGPoint;
    use foreign_types::ForeignType;

    type AXUIElementRef = *const c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> i32;
        fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> i32;
    }

    /// `failed`: what the user is told, the same as when the event itself cannot be made.
    fn source(failed: &str) -> Result<CGEventSource, String> {
        CGEventSource::new(CGEventSourceStateID::HIDSystemState).map_err(|_| {
            eprintln!("Patty: CGEventSource could not be made");
            failed.to_string()
        })
    }

    fn flags(mods: &[Modifier]) -> CGEventFlags {
        let mut f = CGEventFlags::empty();
        for m in mods {
            f |= match m {
                Modifier::Ctrl => CGEventFlags::CGEventFlagControl,
                Modifier::Alt => CGEventFlags::CGEventFlagAlternate,
                Modifier::Shift => CGEventFlags::CGEventFlagShift,
                Modifier::Cmd => CGEventFlags::CGEventFlagCommand,
            };
        }
        f
    }

    /// A real keypad key carries this flag, and some apps (Illustrator) look at it.
    fn key_flags(code: u16, mods: &[Modifier]) -> CGEventFlags {
        let mut f = flags(mods);
        if crate::keymap::is_numpad_mac_code(code) {
            f |= CGEventFlags::CGEventFlagNumericPad;
        }
        f
    }

    /// Without the permission macOS drops what is sent and says nothing.
    fn check_trusted() -> Result<(), String> {
        is_trusted()
            .then_some(())
            .ok_or_else(|| t("「アクセシビリティ」の許可がないため、実行できませんでした").into())
    }

    /// `also_held`: modifiers held by other controls apply to these events too
    /// (FM-1 ⇧ held + FM-1 "a" = "A").
    pub fn post(events: &[KeyEvent], also_held: &[Modifier]) -> Result<(), String> {
        if events.iter().any(|e| e.down) {
            check_trusted()?;
        }
        let source = source(t(KEY_FAILED))?;
        for e in events {
            let ev = CGEvent::new_keyboard_event(source.clone(), e.code, e.down)
                .map_err(|_| t(KEY_FAILED).to_string())?;
            if e.modifier_key {
                ev.set_type(CGEventType::FlagsChanged);
            }
            let mut all = e.mods.clone();
            all.extend_from_slice(also_held);
            ev.set_flags(key_flags(e.code, &all));
            ev.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OWN_EVENT_MARK);
            ev.post(CGEventTapLocation::HID);
        }
        Ok(())
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
        fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    /// Media keys are not key codes on macOS but system-defined events, which only NSEvent can build.
    fn media_event(key: MediaKey, down: bool) -> Option<CGEvent> {
        type Other = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            usize,
            CGPoint,
            usize,
            f64,
            isize,
            *mut c_void,
            i16,
            isize,
            isize,
        ) -> *mut c_void;
        type Get = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        const SYSTEM_DEFINED: usize = 14;
        const AUX_CONTROL_BUTTONS: i16 = 8;
        // NX_KEYTYPE_* from IOKit/hidsystem/ev_keymap.h.
        let code: isize = match key {
            MediaKey::PlayPause => 16,
            MediaKey::Next => 17,
            MediaKey::Previous => 18,
            MediaKey::VolumeUp => 0,
            MediaKey::VolumeDown => 1,
            MediaKey::Mute => 7,
            MediaKey::Shuffle | MediaKey::Repeat => return None, // asked for in `music`
        };
        let state: isize = if down { 0xA } else { 0xB };
        // SAFETY: the signatures match the two NSEvent methods; the CGEvent belongs to the
        // autoreleased NSEvent, so it is retained before the pool is drained.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let other: Other = std::mem::transmute(objc_msgSend as *const ());
            let get: Get = std::mem::transmute(objc_msgSend as *const ());
            let event = other(
                objc_getClass(c"NSEvent".as_ptr()),
                sel_registerName(
                    c"otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:".as_ptr(),
                ),
                SYSTEM_DEFINED,
                CGPoint::new(0.0, 0.0),
                (state as usize) << 8,
                0.0,
                0,
                std::ptr::null_mut(),
                AUX_CONTROL_BUTTONS,
                (code << 16) | (state << 8),
                -1,
            );
            let cg = if event.is_null() {
                std::ptr::null_mut()
            } else {
                get(event, sel_registerName(c"CGEvent".as_ptr()))
            };
            let out = (!cg.is_null()).then(|| {
                CFRetain(cg);
                CGEvent::from_ptr(cg as *mut _)
            });
            objc_autoreleasePoolPop(pool);
            out
        }
    }

    /// Presses a media key; the system passes it to the app that is playing.
    pub fn media_key(key: MediaKey) -> Result<(), String> {
        check_trusted()?;
        for down in [true, false] {
            let ev = media_event(key, down).ok_or_else(|| t(KEY_FAILED).to_string())?;
            ev.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OWN_EVENT_MARK);
            ev.post(CGEventTapLocation::HID);
        }
        Ok(())
    }

    /// Types text as Unicode key events (up to 20 UTF-16 units per event, preserving surrogate pairs),
    /// without the clipboard.
    pub fn type_text(text: &str) -> Result<(), String> {
        check_trusted()?;
        let source = source(t(TEXT_FAILED))?;
        for chunk in utf16_chunks(text, 20) {
            for down in [true, false] {
                let ev = CGEvent::new_keyboard_event(source.clone(), 0, down)
                    .map_err(|_| t(TEXT_FAILED).to_string())?;
                ev.set_string_from_utf16_unchecked(&chunk);
                ev.set_flags(CGEventFlags::empty());
                ev.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OWN_EVENT_MARK);
                ev.post(CGEventTapLocation::HID);
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// The pointer position (global coordinates).
    pub fn mouse_position() -> Result<(f64, f64), String> {
        let ev = CGEvent::new(source(t(POSITION_FAILED))?)
            .map_err(|_| t(POSITION_FAILED).to_string())?;
        let p = ev.location();
        Ok((p.x, p.y))
    }

    pub fn click(point: Option<(f64, f64)>, button: MouseButton, clicks: u8) -> Result<(), String> {
        check_trusted()?;
        let source = source(t(CLICK_FAILED))?;
        let (x, y) = match point {
            Some(p) => p,
            None => mouse_position()?,
        };
        let at = CGPoint::new(x, y);
        let (down_t, up_t, btn) = match button {
            MouseButton::Left => (
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
                CGMouseButton::Left,
            ),
            MouseButton::Right => (
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
                CGMouseButton::Right,
            ),
            MouseButton::Middle => (
                CGEventType::OtherMouseDown,
                CGEventType::OtherMouseUp,
                CGMouseButton::Center,
            ),
        };
        if point.is_some() {
            let mv = CGEvent::new_mouse_event(source.clone(), CGEventType::MouseMoved, at, btn)
                .map_err(|_| t(CLICK_FAILED).to_string())?;
            mv.post(CGEventTapLocation::HID);
            thread::sleep(Duration::from_millis(15));
        }
        for n in 1..=clicks.max(1) {
            for kind in [down_t, up_t] {
                let ev = CGEvent::new_mouse_event(source.clone(), kind, at, btn)
                    .map_err(|_| t(CLICK_FAILED).to_string())?;
                ev.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, n as i64);
                ev.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OWN_EVENT_MARK);
                ev.post(CGEventTapLocation::HID);
            }
            thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    }

    // ---- Accessibility: menu items ----

    /// An AX element we own (released on drop).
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

        fn title(&self) -> String {
            self.attr("AXTitle")
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string())
                .unwrap_or_default()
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

        /// `app`: the name of the app the item is in.
        fn press(&self, app: &str) -> Result<(), String> {
            let action = CFString::new("AXPress");
            match unsafe { AXUIElementPerformAction(self.raw(), action.as_concrete_TypeRef()) } {
                0 => Ok(()),
                e => Err(menu_press_error(e, app)),
            }
        }
    }

    /// Presses a menu item of the frontmost app by its titles, from the menu bar down.
    pub fn press_menu(path: &[String]) -> Result<(), String> {
        if !is_trusted() {
            return Err(t(MENU_NOT_TRUSTED).into());
        }
        let system =
            Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide()) });
        let app = system
            .element("AXFocusedApplication")
            .ok_or(t("前面のアプリケーションが見つかりません"))?;
        let bar = app.element("AXMenuBar").ok_or(t(
            "前面のアプリケーションのメニュー項目を取得できませんでした",
        ))?;
        let mut items = bar.children();
        for (depth, wanted) in path.iter().enumerate() {
            let Some(item) = items
                .into_iter()
                .find(|i| menu_title_matches(&i.title(), wanted))
            else {
                return Err(tf!(
                    "メニュー「{}」が見つかりません。メニュー項目を再取得して設定してください",
                    path[..=depth].join(" > ")
                ));
            };
            if depth + 1 == path.len() {
                if !item.enabled() {
                    return Err(tf!("メニュー「{}」は現在使用できません", path.join(" > ")));
                }
                return item.press(&app.title());
            }
            // A menu bar item or submenu item holds its menu as the only child.
            items = item
                .children()
                .into_iter()
                .flat_map(|menu| menu.children())
                .collect();
        }
        Err(t("メニューが指定されていません").into())
    }

    pub fn is_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::mem::size_of;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    use crate::keymap;
    use crate::menus;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, ExpandCollapseState_Collapsed, IUIAutomation, IUIAutomationElement,
        IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
        IUIAutomationLegacyIAccessiblePattern, TreeScope_Children, TreeScope_Subtree,
        UIA_ExpandCollapsePatternId, UIA_InvokePatternId, UIA_LegacyIAccessiblePatternId,
        UIA_MenuBarControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_CHAR,
        MAPVK_VK_TO_VSC, MAPVK_VSC_TO_VK_EX, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK,
        VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_RETURN, VK_VOLUME_DOWN, VK_VOLUME_MUTE,
        VK_VOLUME_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetMenu, GetMenuItemCount, GetMenuItemID, GetMenuState,
        GetMenuStringW, GetSubMenu, GetWindowThreadProcessId, HMENU, MF_BYPOSITION, MF_DISABLED,
        MF_GRAYED, MF_POPUP, MF_SEPARATOR, PostMessageW, SetCursorPos, WM_COMMAND,
    };

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetKeyboardLayout(id_thread: u32) -> *mut std::ffi::c_void;
        fn MapVirtualKeyExW(code: u32, map_type: u32, dwhkl: *mut std::ffi::c_void) -> u32;
    }

    fn send_inputs(inputs: &[INPUT], failed: &str) -> Result<(), String> {
        if inputs.is_empty() {
            return Ok(());
        }
        let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
        if sent as usize != inputs.len() {
            return Err(failed.into());
        }
        Ok(())
    }

    fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: OWN_EVENT_MARK as usize,
                },
            },
        }
    }

    fn foreground_keyboard_layout() -> Option<*mut std::ffi::c_void> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let tid = unsafe { GetWindowThreadProcessId(hwnd, None) };
        if tid == 0 {
            return None;
        }
        let hkl = unsafe { GetKeyboardLayout(tid) };
        if hkl.is_null() { None } else { Some(hkl) }
    }

    /// `also_held`: on Windows, SendInput relies on the OS's global key state rather than per-event
    /// modifier flags. Modifiers held by another hold action must not be released when a tapped
    /// shortcut finishes, so we suppress key-up events for modifiers present in `also_held`.
    pub fn post(events: &[KeyEvent], also_held: &[Modifier]) -> Result<(), String> {
        let filtered = filter_windows_events(events, also_held);
        let mut keys = SENT.lock().unwrap_or_else(|p| p.into_inner());
        let result = send_keys(&mut keys, &filtered);
        if keys.owes() && !RETRYING.swap(true, Ordering::SeqCst) {
            let started = thread::Builder::new()
                .name("patty-key-up".into())
                .spawn(retry_key_ups);
            if let Err(e) = started {
                RETRYING.store(false, Ordering::SeqCst);
                eprintln!("Patty: could not start the key-up thread: {e}");
            }
        }
        result
    }

    static SENT: Mutex<SentKeys> = Mutex::new(SentKeys {
        down: std::collections::BTreeMap::new(),
        owed: std::collections::BTreeSet::new(),
    });
    /// Changed only while `SENT` is locked.
    static RETRYING: AtomicBool = AtomicBool::new(false);

    fn retry_key_ups() {
        loop {
            thread::sleep(Duration::from_millis(200));
            let mut keys = SENT.lock().unwrap_or_else(|p| p.into_inner());
            let _ = send_keys(&mut keys, &[]); // refused again: the next round tries once more
            if !keys.owes() {
                RETRYING.store(false, Ordering::SeqCst);
                return;
            }
        }
    }

    fn send_keys(keys: &mut SentKeys, events: &[KeyEvent]) -> Result<(), String> {
        let fg_hkl = foreground_keyboard_layout();
        let plan = keys.plan(events, |code| {
            let win_key = keymap::win_from_mac_code(code)?;
            let (vk, scan) = keymap::resolve_win_key(
                win_key,
                |sc| unsafe {
                    fg_hkl
                        .map(|hkl| MapVirtualKeyExW(sc, MAPVK_VSC_TO_VK_EX.0, hkl))
                        .filter(|&v| v != 0)
                        .unwrap_or_else(|| MapVirtualKeyW(sc, MAPVK_VSC_TO_VK_EX))
                },
                |v| unsafe {
                    fg_hkl
                        .map(|hkl| MapVirtualKeyExW(v, MAPVK_VK_TO_VSC.0, hkl))
                        .filter(|&sc| sc != 0)
                        .unwrap_or_else(|| MapVirtualKeyW(v, MAPVK_VK_TO_VSC))
                },
                |v| unsafe {
                    fg_hkl
                        .map(|hkl| MapVirtualKeyExW(v, MAPVK_VK_TO_CHAR.0, hkl))
                        .unwrap_or_else(|| MapVirtualKeyW(v, MAPVK_VK_TO_CHAR))
                },
            );
            Ok((vk, scan, win_key.extended))
        })?;
        if plan.is_empty() {
            return Ok(());
        }
        let inputs: Vec<INPUT> = plan
            .iter()
            .map(|(_, (vk, scan, extended), down)| {
                let mut flags = KEYBD_EVENT_FLAGS(0);
                if *extended {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                if !down {
                    flags |= KEYEVENTF_KEYUP;
                }
                key_input(*vk, *scan, flags)
            })
            .collect();
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) } as usize;
        keys.done(&plan, sent);
        if sent != inputs.len() {
            return Err(t(KEY_FAILED).into());
        }
        Ok(())
    }

    /// Presses a media key; Windows passes it to the app that is playing.
    pub fn media_key(key: MediaKey) -> Result<(), String> {
        let vk = match key {
            MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
            MediaKey::Next => VK_MEDIA_NEXT_TRACK,
            MediaKey::Previous => VK_MEDIA_PREV_TRACK,
            MediaKey::VolumeUp => VK_VOLUME_UP,
            MediaKey::VolumeDown => VK_VOLUME_DOWN,
            MediaKey::Mute => VK_VOLUME_MUTE,
            MediaKey::Shuffle => return Err(t("シャッフルはMacだけで使用できます").into()),
            MediaKey::Repeat => return Err(t("リピートはMacだけで使用できます").into()),
        }
        .0;
        send_inputs(
            &[
                key_input(vk, 0, KEYEVENTF_EXTENDEDKEY),
                key_input(vk, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
            ],
            t(KEY_FAILED),
        )
    }

    /// Types text as Unicode key events (20 UTF-16 units per batch), without the clipboard.
    pub fn type_text(text: &str) -> Result<(), String> {
        for chunk in utf16_chunks(text, 20) {
            let mut inputs = Vec::with_capacity(chunk.len() * 2);
            for unit in chunk {
                // Many apps ignore a line feed sent as a character.
                let (vk, unit, flags) = match unit {
                    0x0D => continue,
                    0x0A => (VK_RETURN.0, 0, KEYBD_EVENT_FLAGS(0)),
                    _ => (0, unit, KEYEVENTF_UNICODE),
                };
                inputs.push(key_input(vk, unit, flags));
                inputs.push(key_input(vk, unit, flags | KEYEVENTF_KEYUP));
            }
            send_inputs(&inputs, t(TEXT_FAILED))?;
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// The pointer position (global screen coordinates).
    pub fn mouse_position() -> Result<(f64, f64), String> {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.map_err(|_| t(POSITION_FAILED).to_string())?;
        Ok((pt.x as f64, pt.y as f64))
    }

    pub fn click(point: Option<(f64, f64)>, button: MouseButton, clicks: u8) -> Result<(), String> {
        if let Some((x, y)) = point {
            unsafe { SetCursorPos(x.round() as i32, y.round() as i32) }
                .map_err(|_| t("マウスを移動できませんでした").to_string())?;
            thread::sleep(Duration::from_millis(15));
        }
        let (down_flag, up_flag) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        for _ in 1..=clicks.max(1) {
            let pair = [
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: 0,
                            dwFlags: down_flag,
                            time: 0,
                            dwExtraInfo: OWN_EVENT_MARK as usize,
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: 0,
                            dwFlags: up_flag,
                            time: 0,
                            dwExtraInfo: OWN_EVENT_MARK as usize,
                        },
                    },
                },
            ];
            send_inputs(&pair, t(CLICK_FAILED))?;
            thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    }

    // ---- Menu items: Win32 HMENU first, UI Automation fallback ----

    fn win_menu_matches(actual: &str, wanted: &str) -> bool {
        menu_title_matches(actual, wanted)
            || menu_title_matches(&menus::clean_win_menu_title(actual), wanted)
    }

    enum HmenuOutcome {
        Executed,
        TopLevelNotFound,
        Err(String),
    }

    fn press_win32_hmenu(hwnd: HWND, root_menu: HMENU, path: &[String]) -> HmenuOutcome {
        let mut cur_menu = root_menu;
        for (depth, wanted) in path.iter().enumerate() {
            let count = unsafe { GetMenuItemCount(Some(cur_menu)) };
            let mut matched_idx: Option<(i32, u32)> = None;
            for i in 0..count {
                let pos = i as u32;
                let state = unsafe { GetMenuState(cur_menu, pos, MF_BYPOSITION) };
                let is_popup = (state & MF_POPUP.0) != 0;
                if state == u32::MAX || (!is_popup && (state & MF_SEPARATOR.0) != 0) {
                    continue;
                }
                let mut buf = [0u16; 256];
                let len = unsafe { GetMenuStringW(cur_menu, pos, Some(&mut buf), MF_BYPOSITION) };
                if len <= 0 {
                    continue;
                }
                let raw_title = String::from_utf16_lossy(&buf[..len as usize]);
                if win_menu_matches(&raw_title, wanted) {
                    matched_idx = Some((i, state));
                    break;
                }
            }
            let Some((idx, state)) = matched_idx else {
                if depth == 0 {
                    return HmenuOutcome::TopLevelNotFound;
                }
                return HmenuOutcome::Err(tf!(
                    "メニュー「{}」が見つかりません。メニュー項目を再取得して設定してください",
                    path[..=depth].join(" > ")
                ));
            };
            if depth + 1 == path.len() {
                if (state & (MF_DISABLED.0 | MF_GRAYED.0)) != 0 {
                    return HmenuOutcome::Err(tf!(
                        "メニュー「{}」は現在使用できません",
                        path.join(" > ")
                    ));
                }
                let cmd_id = unsafe { GetMenuItemID(cur_menu, idx) };
                if cmd_id == u32::MAX {
                    return HmenuOutcome::Err(tf!(
                        "メニュー「{}」を実行できませんでした。メニュー項目を再取得して設定してください",
                        path.join(" > ")
                    ));
                }
                if let Err(e) = unsafe {
                    PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(cmd_id as usize), LPARAM(0))
                } {
                    return HmenuOutcome::Err(tf!("メニューを実行できませんでした ({e})"; e = e));
                }
                return HmenuOutcome::Executed;
            }
            let sub = unsafe { GetSubMenu(cur_menu, idx) };
            if sub.0.is_null() {
                return HmenuOutcome::Err(tf!(
                    "メニュー「{}」が見つかりません。メニュー項目を再取得して設定してください",
                    path[..=depth + 1].join(" > ")
                ));
            }
            cur_menu = sub;
        }
        HmenuOutcome::Err(t("メニューが指定されていません").into())
    }

    fn element_name(el: &IUIAutomationElement) -> String {
        unsafe { el.CurrentName() }
            .map(|s| s.to_string())
            .unwrap_or_default()
    }

    fn element_enabled(el: &IUIAutomationElement) -> bool {
        unsafe { el.CurrentIsEnabled() }
            .map(|b| b.as_bool())
            .unwrap_or(true)
    }

    fn find_matching(
        candidates: Vec<IUIAutomationElement>,
        wanted: &str,
    ) -> Option<IUIAutomationElement> {
        candidates
            .into_iter()
            .find(|el| win_menu_matches(&element_name(el), wanted))
    }

    fn expand_menu_item(el: &IUIAutomationElement) -> Result<(), String> {
        if let Ok(pat) = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            )
        } {
            let state = unsafe { pat.CurrentExpandCollapseState() };
            if state == Ok(ExpandCollapseState_Collapsed) {
                let _ = unsafe { pat.Expand() };
            }
            return Ok(());
        }
        if let Ok(inv) =
            unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        {
            let _ = unsafe { inv.Invoke() };
            return Ok(());
        }
        if let Ok(leg) = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )
        } {
            let _ = unsafe { leg.DoDefaultAction() };
            return Ok(());
        }
        Ok(())
    }

    fn invoke_menu_item(el: &IUIAutomationElement) -> Result<(), String> {
        if let Ok(inv) =
            unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        {
            return unsafe { inv.Invoke() }
                .map_err(|e| tf!("メニューを実行できませんでした ({e})"; e = e));
        }
        if let Ok(leg) = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )
        } {
            return unsafe { leg.DoDefaultAction() }
                .map_err(|e| tf!("メニューを実行できませんでした ({e})"; e = e));
        }
        if let Ok(pat) = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            )
        } {
            return unsafe { pat.Expand() }
                .map_err(|e| tf!("メニューを実行できませんでした ({e})"; e = e));
        }
        Err(t(MENU_NOT_PRESSABLE).into())
    }

    /// Presses a menu item of the frontmost app by its titles, from the menu bar down.
    pub fn press_menu(path: &[String]) -> Result<(), String> {
        if path.is_empty() {
            return Err(t("メニューが指定されていません").into());
        }
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err(t("前面のアプリケーションが見つかりません").into());
        }

        // 1. Standard Win32 HMENU path (works directly via WM_COMMAND without opening popups).
        //    Only fall through to UI Automation when the top-level menu title is absent from HMENU.
        let hmenu = unsafe { GetMenu(hwnd) };
        let hmenu_had_bar = !hmenu.0.is_null() && unsafe { GetMenuItemCount(Some(hmenu)) } > 0;
        if hmenu_had_bar {
            match press_win32_hmenu(hwnd, hmenu, path) {
                HmenuOutcome::Executed => return Ok(()),
                HmenuOutcome::Err(e) => return Err(e),
                HmenuOutcome::TopLevelNotFound => {}
            }
        }

        // 2. UI Automation path (WinUI 3, Qt, WPF, custom menu bars).
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let uia: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                .map_err(uia_failed)?;
        let window = unsafe { uia.ElementFromHandle(hwnd) }
            .map_err(|_| t("前面のアプリケーションが見つかりません").to_string())?;

        let bar_cond = menus::control_type_condition(&uia, UIA_MenuBarControlTypeId.0)?;
        let menu_cond = menus::control_type_condition(&uia, UIA_MenuControlTypeId.0)?;
        let item_cond = menus::control_type_condition(&uia, UIA_MenuItemControlTypeId.0)?;

        // Prefer the application menu bar (excluding the window's system menu bar if there are multiple).
        let bars = unsafe { window.FindAll(TreeScope_Subtree, &bar_cond) }
            .map(menus::collect_elements)
            .unwrap_or_default();
        if bars.is_empty() {
            if hmenu_had_bar {
                return Err(tf!(
                    "メニュー「{}」が見つかりません。メニュー項目を再取得して設定してください",
                    path[0]
                ));
            }
            return Err(t("前面のアプリケーションのメニュー項目を取得できませんでした").into());
        }
        let mut items: Vec<IUIAutomationElement> = bars
            .iter()
            .filter(|b| {
                let name = element_name(b);
                !name.eq_ignore_ascii_case("system") && name != "システム"
            })
            .flat_map(|b| {
                unsafe { b.FindAll(TreeScope_Children, &item_cond) }
                    .map(menus::collect_elements)
                    .unwrap_or_default()
            })
            .collect();

        for (depth, wanted) in path.iter().enumerate() {
            let Some(item) = find_matching(items, wanted) else {
                return Err(tf!(
                    "メニュー「{}」が見つかりません。メニュー項目を再取得して設定してください",
                    path[..=depth].join(" > ")
                ));
            };
            if depth + 1 == path.len() {
                if !element_enabled(&item) {
                    return Err(tf!("メニュー「{}」は現在使用できません", path.join(" > ")));
                }
                return invoke_menu_item(&item);
            }
            let existing_menus = menus::snapshot_open_menus(&uia, &window, &menu_cond);
            expand_menu_item(&item)?;
            items = menus::find_submenu_items(
                &uia,
                &window,
                &item,
                &menu_cond,
                &item_cond,
                &existing_menus,
            );
        }
        Err(t("メニューが指定されていません").into())
    }

    pub fn is_trusted() -> bool {
        true
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::*;

    const NOT_YET: &str = "このOSではまだ動きません";

    pub fn post(_events: &[KeyEvent], _also_held: &[Modifier]) -> Result<(), String> {
        Err(t(NOT_YET).into())
    }
    pub fn media_key(_key: MediaKey) -> Result<(), String> {
        Err(t(NOT_YET).into())
    }
    pub fn type_text(_text: &str) -> Result<(), String> {
        Err(t(NOT_YET).into())
    }
    pub fn mouse_position() -> Result<(f64, f64), String> {
        Err(t(NOT_YET).into())
    }
    pub fn click(_point: Option<(f64, f64)>, _b: MouseButton, _c: u8) -> Result<(), String> {
        Err(t(NOT_YET).into())
    }
    pub fn press_menu(_path: &[String]) -> Result<(), String> {
        Err(t(NOT_YET).into())
    }
    pub fn is_trusted() -> bool {
        true
    }
}

pub use imp::{click, is_trusted, media_key, mouse_position, post, press_menu, type_text};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_that_could_not_be_pressed_tells_only_what_is_known() {
        let told = |code| menu_press_error(code, "CLIP STUDIO PAINT");
        // It may have run: not told as a failure.
        assert_eq!(told(-25204), "CLIP STUDIO PAINTから応答がありません");
        assert_eq!(told(-25206), MENU_NOT_PRESSABLE);
        assert_eq!(told(-25211), MENU_NOT_TRUSTED);
        assert_eq!(told(-25200), "メニューを実行できませんでした (-25200)");
        assert!(menu_press_error(-25208, "").starts_with("アプリケーションは、"));
    }

    #[test]
    fn menu_titles() {
        assert!(menu_title_matches("新規レイヤー…", "新規レイヤー"));
        assert!(menu_title_matches("Save As...", "save as"));
        assert!(!menu_title_matches("保存", "別名で保存"));
    }

    fn ev(code: u16, down: bool) -> KeyEvent {
        KeyEvent {
            code,
            down,
            mods: vec![],
            modifier_key: false,
        }
    }

    #[test]
    fn a_key_goes_up_as_it_went_down() {
        let mut keys = SentKeys::default();
        let plan = keys
            .plan(&[ev(7, true)], |_| Ok((0xBA, 0x27, false)))
            .unwrap();
        keys.done(&plan, 1);
        // The layout changed: the same key now resolves to another virtual key.
        let up = keys
            .plan(&[ev(7, false)], |_| Ok((0xBB, 0x27, false)))
            .unwrap();
        assert_eq!(up, vec![(7, (0xBA, 0x27, false), false)]);
        keys.done(&up, 1);
        let again = keys
            .plan(&[ev(7, true)], |_| Ok((0xBB, 0x27, false)))
            .unwrap();
        assert_eq!(again[0].1.0, 0xBB);
    }

    #[test]
    fn a_key_windows_does_not_have_keeps_no_other_key_down() {
        let mut keys = SentKeys::default();
        let resolve = |code| match code {
            9 => Err("not on Windows".to_string()),
            _ => Ok((code, 0, false)),
        };
        let plan = keys.plan(&[ev(1, true)], resolve).unwrap();
        keys.done(&plan, 1);
        assert!(keys.plan(&[ev(9, true)], resolve).is_err());
        let ups = keys.plan(&[ev(9, false), ev(1, false)], resolve).unwrap();
        assert_eq!(ups, vec![(1, (1, 0, false), false)]);
    }

    #[test]
    fn a_refused_key_up_is_owed() {
        let mut keys = SentKeys::default();
        let resolve = |code| Ok((code, 0, false));
        let plan = keys.plan(&[ev(1, true)], resolve).unwrap();
        keys.done(&plan, 1);
        let plan = keys.plan(&[ev(1, false)], resolve).unwrap();
        keys.done(&plan, 0);
        assert!(keys.owes());
        let plan = keys.plan(&[ev(2, true), ev(2, false)], resolve).unwrap();
        assert_eq!(plan[0], (1, (1, 0, false), false));
        // A whole tap that was refused owes nothing more.
        keys.done(&plan, 1);
        assert!(!keys.owes());
        // Pressed again before it got through: nothing is owed until the next release.
        let plan = keys.plan(&[ev(1, true)], resolve).unwrap();
        keys.done(&plan, 1);
        let plan = keys.plan(&[ev(1, false)], resolve).unwrap();
        keys.done(&plan, 0);
        let plan = keys.plan(&[ev(1, true)], resolve).unwrap();
        assert_eq!(plan.len(), 1);
        keys.done(&plan, 1);
        assert!(!keys.owes());
    }

    #[test]
    fn windows_filter_preserves_held_modifiers_on_overlapping_shortcut() {
        let ctrl_z = crate::config::Action::Key {
            key: "KeyZ".into(),
            mods: vec![Modifier::Ctrl],
            hold: false,
        };
        let events = crate::engine::tap(&ctrl_z);
        let ctrl_code = Modifier::Ctrl.mac_code();

        // While Ctrl is held by another control, Ctrl key-up must be suppressed.
        let filtered = filter_windows_events(&events, &[Modifier::Ctrl]);
        assert!(
            !filtered
                .iter()
                .any(|e| !e.down && e.modifier_key && e.code == ctrl_code),
            "Ctrl key-up should be suppressed while Ctrl is still held"
        );
        // KeyZ down and up are still sent.
        let z_code = crate::keymap::mac_code("KeyZ").unwrap();
        assert_eq!(filtered.iter().filter(|e| e.code == z_code).count(), 2);

        // When no modifier is held, Ctrl key-up is sent normally.
        let unfiltered = filter_windows_events(&events, &[]);
        assert!(
            unfiltered
                .iter()
                .any(|e| !e.down && e.modifier_key && e.code == ctrl_code)
        );
    }

    #[test]
    fn utf16_chunks_do_not_split_surrogate_pairs() {
        // 19 ASCII chars + 1 emoji (2 UTF-16 code units) => boundary at 20 would split the surrogate pair.
        let text = format!("{}😀tail", "a".repeat(19));
        let chunks = utf16_chunks(&text, 20);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].len(), 19);
        for chunk in &chunks {
            assert!(
                String::from_utf16(chunk).is_ok(),
                "chunk must be valid UTF-16 without lone surrogates: {chunk:?}"
            );
        }
        let reconstructed: String = chunks
            .iter()
            .map(|c| String::from_utf16(c).unwrap())
            .collect();
        assert_eq!(reconstructed, text);
    }

    /// Needs a player with something to play: `cargo test -- --ignored --nocapture live_media_keys`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "controls whatever is playing"]
    fn live_media_keys() {
        let state = || {
            let script = r#"tell application id "com.spotify.client" to return (player state as text) & " | " & (name of current track)"#;
            let out = std::process::Command::new("/usr/bin/osascript")
                .args(["-e", script])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        println!("trusted={} before: {}", imp::is_trusted(), state());
        for key in [
            MediaKey::PlayPause,
            MediaKey::Next,
            MediaKey::Previous,
            MediaKey::PlayPause,
        ] {
            let r = media_key(key);
            std::thread::sleep(std::time::Duration::from_millis(2500));
            println!("{key:?}: {r:?} -> {}", state());
        }
    }
}
