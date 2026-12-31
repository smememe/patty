//! Small text memo kept above every app (macOS & Windows). ⌘/Ctrl + / − change the size of the
//! whole text, big enough to copy a kanji by hand.

use crate::i18n::t;
use crate::tf;
use serde::{Deserialize, Serialize};

// Shared by the macOS and Windows windows.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const WINDOW_MAX_W: i32 = 600;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const WINDOW_MAX_H: i32 = 440;

#[cfg(any(target_os = "macos", test))]
fn clamp_mac_frame(x: f64, y: f64, width: f64, height: f64) -> (f64, f64, f64, f64) {
    let w = width.min(f64::from(WINDOW_MAX_W));
    let h = height.min(f64::from(WINDOW_MAX_H));
    (x, y + (height - h), w, h)
}

const SIZE_MIN: f64 = 12.0;
const SIZE_MAX: f64 = 110.0;
const SIZE_DEFAULT: f64 = 18.0;
const SIZE_STEP: f64 = 1.25;
/// Characters the memo holds. A line break counts as one, also as `\r\n` on Windows.
const TEXT_MAX: usize = 200;

/// Saved next to config.json as memo.json. Only text travels with settings.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Memo {
    on: bool,
    size: f64,
    pub(crate) text: String,
}

impl Default for Memo {
    fn default() -> Self {
        Memo {
            on: false,
            size: SIZE_DEFAULT,
            text: String::new(),
        }
    }
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zoom {
    In,
    Out,
    Reset,
}

/// ⌘ with this key changes the size. `;` is the unshifted + of a Japanese keyboard, `=` of a US one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn zoom_key(key: &str) -> Option<Zoom> {
    match key {
        "+" | "=" | ";" => Some(Zoom::In),
        "-" | "_" => Some(Zoom::Out),
        "0" => Some(Zoom::Reset),
        _ => None,
    }
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn zoomed(size: f64, zoom: Zoom) -> f64 {
    let next = match zoom {
        Zoom::In => size * SIZE_STEP,
        Zoom::Out => size / SIZE_STEP,
        Zoom::Reset => SIZE_DEFAULT,
    };
    clamp_size(next)
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn clamp_size(size: f64) -> f64 {
    if size.is_finite() {
        size.round().clamp(SIZE_MIN, SIZE_MAX)
    } else {
        SIZE_DEFAULT
    }
}

/// UTF-16 offsets where each character of `text` starts, and its end; `\r\n` is one character.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn char_starts(text: &[u16]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(text.len() + 1);
    let mut i = 0;
    while i < text.len() {
        starts.push(i);
        let pair = matches!(
            (text[i], text.get(i + 1)),
            (0xD800..=0xDBFF, Some(0xDC00..=0xDFFF)) | (0x0D, Some(0x0A))
        );
        i += if pair { 2 } else { 1 };
    }
    starts.push(text.len());
    starts
}

/// The UTF-16 range to delete so that `text` keeps `TEXT_MAX` characters: what was just typed or
/// pasted, which ends at `caret`. None when the text fits.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn excess_before(text: &[u16], caret: usize) -> Option<std::ops::Range<usize>> {
    let starts = char_starts(text);
    let count = starts.len() - 1;
    let excess = count.checked_sub(TEXT_MAX).filter(|&n| n > 0)?;
    // The character boundary at or before the caret.
    let at = starts.partition_point(|&s| s <= caret).saturating_sub(1);
    let from = at.saturating_sub(excess);
    Some(starts[from]..starts[from + excess])
}

/// Whether replacing `range` of `text` with something can keep it within `TEXT_MAX` characters.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn has_room(text: &[u16], range: std::ops::Range<usize>) -> bool {
    let count = |t: &[u16]| char_starts(t).len() - 1;
    let end = range.end.min(text.len());
    let start = range.start.min(end);
    count(text) - count(&text[start..end]) < TEXT_MAX
}

/// At most `TEXT_MAX` characters, for a memo saved before the limit or edited by hand.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub(crate) fn clamp_text(text: &str) -> String {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let starts = char_starts(&utf16);
    match starts.get(TEXT_MAX) {
        Some(&end) if end < utf16.len() => String::from_utf16_lossy(&utf16[..end]),
        _ => text.to_string(),
    }
}

#[cfg(target_os = "windows")]
pub use imp::{external_foreground_window, window_before_memo};

/// Whether a window of this class comes to the front only on the way to another one: the taskbar, a menu, the
/// list of Alt+Tab.
#[cfg(any(target_os = "windows", test))]
fn is_passing_class(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "#32768"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "XamlExplorerHostIslandWindow"
    )
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use imp::{flush, forget_edits, hold_saves, init, is_in_front, resume_saves, toggle};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn is_in_front() -> bool {
    false
}

/// Whether the memo in front is used next to a window of Patty, not next to another app.
#[cfg(target_os = "windows")]
pub fn is_beside_patty() -> bool {
    window_before_memo().is_some_and(imp::is_own_process)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn toggle() -> Result<(), String> {
    Err(t("フロートメモは、今のところMacとWindowsだけで使用できます").into())
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::time::Duration;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool, ProtocolObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{
        NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAutoresizingMaskOptions,
        NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags, NSFloatingWindowLevel, NSFont,
        NSPanel, NSScreen, NSScrollView, NSTextDelegate, NSTextView, NSTextViewDelegate,
        NSWindowButton, NSWindowCollectionBehavior, NSWindowDelegate, NSWindowStyleMask,
        NSWindowTitleVisibility,
    };
    use objc2_foundation::{
        NSNotification, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString,
    };
    use tauri::AppHandle;

    /// Yu Gothic, also standard on Windows. macOS downloads it, so Hiragino stands in when it is missing.
    const FONTS: [&str; 2] = ["YuGo-Medium", "HiraginoSans-W3"];
    const SAVE_DELAY: Duration = Duration::from_millis(800);

    struct Ctx {
        app: AppHandle,
        path: PathBuf,
        memo: Mutex<Memo>,
        /// Held while writing. True while the file holds a memo that could not be read.
        write: Mutex<bool>,
        /// Whether the file is being replaced from outside: changed only while `write` is locked.
        held: AtomicBool,
        edits: AtomicU64,
    }

    static CTX: OnceLock<Ctx> = OnceLock::new();

    struct Ui {
        panel: Retained<MemoPanel>,
        text: Retained<NSTextView>,
    }

    /// The memo is the window that is typed into.
    static KEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn is_in_front() -> bool {
        KEY.load(std::sync::atomic::Ordering::Relaxed)
    }

    thread_local! {
        // Kept after the first use; a hidden window costs nothing.
        static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    }

    fn lock(c: &Ctx) -> MutexGuard<'_, Memo> {
        c.memo.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn init(app: &AppHandle, dir: &Path) {
        let path = dir.join("memo.json");
        let (mut memo, unread) = read_memo(&path);
        let unread_message = unread.then(|| unread_message(&path));
        memo.size = clamp_size(memo.size);
        memo.text = clamp_text(&memo.text);
        let on = memo.on;
        let _ = CTX.set(Ctx {
            app: app.clone(),
            path,
            memo: Mutex::new(memo),
            write: Mutex::new(unread),
            held: AtomicBool::new(false),
            edits: AtomicU64::new(0),
        });
        if let Some(unread) = unread_message {
            tell(app, &unread);
        }
        if on {
            update(false);
        }
    }

    fn is_on() -> bool {
        CTX.get().is_some_and(|c| lock(c).on)
    }

    pub fn toggle() -> Result<(), String> {
        set_on(!is_on())
    }

    fn set_on(on: bool) -> Result<(), String> {
        let c = CTX
            .get()
            .ok_or_else(|| t("フロートメモの準備ができていません").to_string())?;
        lock(c).on = on;
        save_later();
        update(on);
        Ok(())
    }

    /// Shows or hides the window; `focus` puts the caret in it so typing can start at once.
    fn update(focus: bool) {
        let Some(c) = CTX.get() else { return };
        let run = move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let memo = lock(c).clone();
            // Clone the handles out: showing the window calls back into this module.
            let (panel, text) = UI.with_borrow_mut(|slot| {
                let ui = slot.get_or_insert_with(|| open(mtm, &memo));
                (ui.panel.clone(), ui.text.clone())
            });
            if !memo.on {
                panel.orderOut(None);
            } else if focus {
                panel.makeKeyAndOrderFront(None);
                panel.makeFirstResponder(Some(&text));
            } else {
                panel.orderFrontRegardless();
            }
        };
        if let Err(e) = c.app.run_on_main_thread(run) {
            eprintln!("Patty: could not show the memo: {e}");
        }
    }

    fn write_now(c: &Ctx) -> bool {
        let mut unread = c.write.lock().unwrap_or_else(|p| p.into_inner());
        write(c, &mut unread)
    }

    /// With `Ctx::write` locked by the caller.
    fn write(c: &Ctx, unread: &mut bool) -> bool {
        if c.held.load(Ordering::SeqCst) {
            return false;
        }
        let memo = lock(c).clone();
        report_save(&c.app, save_memo(&c.path, &memo, unread))
    }

    /// Saves once typing has paused.
    fn save_later() {
        let Some(c) = CTX.get() else { return };
        let edit = c.edits.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            std::thread::sleep(SAVE_DELAY);
            if c.edits.load(Ordering::SeqCst) == edit {
                write_now(c);
            }
        });
    }

    /// Before quitting: saves whatever `save_later` has not written yet.
    /// After the file was replaced from outside: what is in memory is not written over it any more.
    pub fn forget_edits() {
        if let Some(c) = CTX.get() {
            c.edits.store(0, Ordering::SeqCst);
        }
    }

    /// Before the file is replaced from outside: saves what is not in it yet, and nothing after that. False when that
    /// failed and nothing is held.
    pub fn hold_saves() -> bool {
        let Some(c) = CTX.get() else { return true };
        let mut unread = c.write.lock().unwrap_or_else(|p| p.into_inner());
        if c.edits.load(Ordering::SeqCst) > 0 && !write(c, &mut unread) {
            return false;
        }
        c.held.store(true, Ordering::SeqCst);
        true
    }

    /// The file was not replaced after all: saves what changed meanwhile.
    pub fn resume_saves() {
        if let Some(c) = CTX.get() {
            {
                let _write = c.write.lock().unwrap_or_else(|p| p.into_inner());
                c.held.store(false, Ordering::SeqCst);
            }
            flush();
        }
    }

    pub fn flush() -> bool {
        match CTX.get() {
            Some(c) if c.edits.load(Ordering::SeqCst) > 0 => write_now(c),
            _ => true,
        }
    }

    fn font(size: f64) -> Retained<NSFont> {
        FONTS
            .iter()
            .find_map(|n| NSFont::fontWithName_size(&NSString::from_str(n), size))
            .unwrap_or_else(|| NSFont::systemFontOfSize(size))
    }

    fn rgb(r: u8, g: u8, b: u8) -> Retained<NSColor> {
        let f = |v: u8| f64::from(v) / 255.0;
        NSColor::colorWithSRGBRed_green_blue_alpha(f(r), f(g), f(b), 1.0)
    }

    fn open(mtm: MainThreadMarker, memo: &Memo) -> Ui {
        let rect = NSRect::new(NSPoint::new(80.0, 420.0), NSSize::new(360.0, 260.0));
        let panel = MemoPanel::new(mtm, rect);
        let paper = rgb(0xFF, 0xFC, 0xEE);
        panel.setTitle(&NSString::from_str(t("Pattyフロートメモ")));
        panel.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        panel.setTitlebarAppearsTransparent(true);
        panel.setBackgroundColor(Some(&paper));
        panel.setLevel(NSFloatingWindowLevel);
        panel.setFloatingPanel(true);
        panel.setHidesOnDeactivate(false);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        panel.setMinSize(NSSize::new(160.0, 120.0));
        panel.setMaxSize(NSSize::new(
            f64::from(WINDOW_MAX_W),
            f64::from(WINDOW_MAX_H),
        ));
        // SAFETY: an AppKit constant that is always present; the window is owned by `Ui`.
        unsafe {
            panel.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameAqua).as_deref());
            panel.setReleasedWhenClosed(false);
        }
        for b in [
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(b) = panel.standardWindowButton(b) {
                b.setHidden(true);
            }
        }

        let scroll = NSTextView::scrollableTextView(mtm);
        scroll.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), rect.size));
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        scroll.setDrawsBackground(false);
        let text = text_view_of(&scroll);
        text.setRichText(false);
        text.setAllowsUndo(true);
        text.setDrawsBackground(false);
        text.setTextColor(Some(&rgb(0x3D, 0x31, 0x18)));
        text.setInsertionPointColor(Some(&rgb(0xFF, 0x6B, 0x2B)));
        text.setTextContainerInset(NSSize::new(8.0, 6.0));
        text.setAutomaticQuoteSubstitutionEnabled(false);
        text.setAutomaticDashSubstitutionEnabled(false);
        text.setAutomaticTextReplacementEnabled(false);
        text.setAutomaticSpellingCorrectionEnabled(false);
        text.setContinuousSpellCheckingEnabled(false);
        text.setFont(Some(&font(memo.size)));
        text.setString(&NSString::from_str(&memo.text));
        text.setDelegate(Some(ProtocolObject::from_ref(&*panel)));
        panel.setDelegate(Some(ProtocolObject::from_ref(&*panel)));
        panel.setContentView(Some(&scroll));
        // AppKit keeps the place and size, and brings the window back onto a screen that exists.
        panel.setFrameAutosaveName(&NSString::from_str("PattyMemo"));
        let frame = panel.frame();
        let (x, y, w, h) = clamp_mac_frame(
            frame.origin.x,
            frame.origin.y,
            frame.size.width,
            frame.size.height,
        );
        if w != frame.size.width || h != frame.size.height {
            panel.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)), false);
            // Its left part, all that is kept, can have been off the screen.
            let kept = panel.frame();
            let seen = NSScreen::screens(mtm).iter().any(|s| {
                let s = s.visibleFrame();
                kept.origin.x < s.origin.x + s.size.width
                    && s.origin.x < kept.origin.x + kept.size.width
                    && kept.origin.y < s.origin.y + s.size.height
                    && s.origin.y < kept.origin.y + kept.size.height
            });
            if !seen {
                panel.center();
            }
        }
        Ui { panel, text }
    }

    /// Whether Japanese (or other input-method text) is still being typed.
    fn has_marked_text(text: &NSTextView) -> bool {
        // SAFETY: NSTextView implements NSTextInputClient, whose hasMarkedText returns a BOOL.
        unsafe { msg_send![text, hasMarkedText] }
    }

    fn text_view_of(scroll: &NSScrollView) -> Retained<NSTextView> {
        scroll
            .documentView()
            .and_then(|v| v.downcast::<NSTextView>().ok())
            .expect("scrollableTextView always holds a text view")
    }

    fn text_view() -> Option<Retained<NSTextView>> {
        UI.with_borrow(|ui| ui.as_ref().map(|u| u.text.clone()))
    }

    fn zoom(z: Zoom) {
        let (Some(c), Some(text)) = (CTX.get(), text_view()) else {
            return;
        };
        let size = {
            let mut memo = lock(c);
            memo.size = zoomed(memo.size, z);
            memo.size
        };
        text.setFont(Some(&font(size)));
        text.scrollRangeToVisible(text.selectedRange());
        save_later();
    }

    /// The usual editing keys: Patty is not the active app here, so its menu bar does not handle them.
    fn edit(key: &str, shift: bool) -> bool {
        let Some(text) = text_view() else {
            return false;
        };
        let none = None::<&AnyObject>;
        // SAFETY: the standard editing commands accept no sender.
        match key {
            "c" => unsafe { text.copy(none) },
            "x" => unsafe { text.cut(none) },
            "v" => unsafe { text.pasteAsPlainText(none) },
            "a" => unsafe { text.selectAll(none) },
            "z" => {
                if let Some(undo) = text.undoManager() {
                    if shift {
                        undo.redo();
                    } else {
                        undo.undo();
                    }
                }
            }
            "w" => hide(),
            _ => return false,
        }
        true
    }

    fn hide() {
        if let Err(e) = set_on(false) {
            eprintln!("Patty: {e}");
        }
    }

    define_class!(
        // SAFETY: NSPanel may be subclassed, and no Drop is added.
        #[unsafe(super(NSPanel))]
        #[thread_kind = MainThreadOnly]
        #[name = "PattyMemoPanel"]
        struct MemoPanel;

        impl MemoPanel {
            #[unsafe(method(canBecomeKeyWindow))]
            fn can_become_key(&self) -> bool {
                true
            }

            #[unsafe(method(performKeyEquivalent:))]
            fn perform_key_equivalent(&self, event: &NSEvent) -> Bool {
                let flags = event.modifierFlags();
                let other = NSEventModifierFlags::Control | NSEventModifierFlags::Option;
                if flags.contains(NSEventModifierFlags::Command) && !flags.intersects(other) {
                    let key = event
                        .charactersIgnoringModifiers()
                        .map(|s| s.to_string().to_lowercase())
                        .unwrap_or_default();
                    if let Some(z) = zoom_key(&key) {
                        zoom(z);
                        return Bool::YES;
                    }
                    if edit(&key, flags.contains(NSEventModifierFlags::Shift)) {
                        return Bool::YES;
                    }
                }
                // SAFETY: passes the same event on to NSPanel.
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }

        unsafe impl NSObjectProtocol for MemoPanel {}

        unsafe impl NSWindowDelegate for MemoPanel {
            #[unsafe(method(windowShouldClose:))]
            fn window_should_close(&self, _sender: &AnyObject) -> bool {
                hide();
                false
            }

            #[unsafe(method(windowDidBecomeKey:))]
            fn window_did_become_key(&self, _note: &NSNotification) {
                KEY.store(true, std::sync::atomic::Ordering::Relaxed);
            }

            #[unsafe(method(windowDidResignKey:))]
            fn window_did_resign_key(&self, _note: &NSNotification) {
                KEY.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        }

        unsafe impl NSTextDelegate for MemoPanel {
            #[unsafe(method(textDidChange:))]
            fn text_did_change(&self, _note: &NSNotification) {
                let (Some(c), Some(text)) = (CTX.get(), text_view()) else {
                    return;
                };
                let current = text.string().to_string();
                // Japanese being typed may go over for a moment; what is over goes once it is settled.
                if !has_marked_text(&text) {
                    let utf16: Vec<u16> = current.encode_utf16().collect();
                    if let Some(cut) = excess_before(&utf16, text.selectedRange().location) {
                        let range = NSRange::new(cut.start, cut.len());
                        let empty = NSString::new();
                        if text.shouldChangeTextInRange_replacementString(range, Some(&empty)) {
                            text.replaceCharactersInRange_withString(range, &empty);
                            // Comes back here with the shorter text, which is then kept.
                            text.didChangeText();
                            return;
                        }
                    }
                }
                lock(c).text = current;
                save_later();
            }
        }

        unsafe impl NSTextViewDelegate for MemoPanel {
            /// Nothing more is typed once the memo is full. A paste goes in and is cut to fit in
            /// `textDidChange`, as is Japanese, which is let through while it is being typed.
            #[unsafe(method(textView:shouldChangeTextInRange:replacementString:))]
            fn should_change_text(
                &self,
                text: &NSTextView,
                range: NSRange,
                replacement: Option<&NSString>,
            ) -> bool {
                let adds = replacement.is_some_and(|r| r.length() > 0);
                !adds || has_marked_text(text) || {
                    let current: Vec<u16> = text.string().to_string().encode_utf16().collect();
                    has_room(&current, range.location..range.location + range.length)
                }
            }
        }
    );

    impl MemoPanel {
        fn new(mtm: MainThreadMarker, rect: NSRect) -> Retained<Self> {
            let style = NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Resizable
                | NSWindowStyleMask::UtilityWindow
                | NSWindowStyleMask::NonactivatingPanel;
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSPanel's designated initializer.
            unsafe {
                msg_send![
                    super(this),
                    initWithContentRect: rect,
                    styleMask: style,
                    backing: NSBackingStoreType::Buffered,
                    defer: false
                ]
            }
        }
    }
}

#[cfg(any(target_os = "windows", test))]
mod win_helpers {
    use super::{WINDOW_MAX_H, WINDOW_MAX_W, Zoom};
    use serde::{Deserialize, Serialize};

    pub const DEFAULT_W: i32 = 360;
    pub const DEFAULT_H: i32 = 260;
    pub const MIN_W: i32 = 200;
    pub const MIN_H: i32 = 140;
    const MAX_SAVED_W: i32 = 4000;
    const MAX_SAVED_H: i32 = 4000;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct WinMemoRect {
        pub x: i32,
        pub y: i32,
        pub width: i32,
        pub height: i32,
    }

    impl WinMemoRect {
        pub fn sanitized(mut self) -> Self {
            self.width = self.width.clamp(MIN_W, MAX_SAVED_W);
            self.height = self.height.clamp(MIN_H, MAX_SAVED_H);
            self
        }

        pub fn capped(mut self, dpi: u32) -> Self {
            self.width = self.width.min(dpi_pixels(WINDOW_MAX_W, dpi));
            self.height = self.height.min(dpi_pixels(WINDOW_MAX_H, dpi));
            self
        }
    }

    /// Maps Windows virtual-key codes held with Ctrl (without Alt) to zoom actions.
    /// `0xBA` is VK_OEM_1 (unshifted `;` / `+` on JIS keyboards), `0xBB` is VK_OEM_PLUS (`=` / `+`).
    pub fn win_ctrl_zoom(vk: u16) -> Option<Zoom> {
        match vk {
            0xBB | 0x6B | 0xBA => Some(Zoom::In),
            0xBD | 0x6D => Some(Zoom::Out),
            0x30 | 0x60 => Some(Zoom::Reset),
            _ => None,
        }
    }

    pub fn to_crlf(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    out.push_str("\r\n");
                }
                '\n' => out.push_str("\r\n"),
                _ => out.push(c),
            }
        }
        out
    }

    pub fn to_lf(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            } else {
                out.push(c);
            }
        }
        out
    }

    /// Around the text; dragged to resize.
    const EDGE: i32 = 6;
    /// Above the text; dragged to move. The cross is in it.
    const TOP: i32 = 28;
    const CLOSE_SIZE: i32 = 20;

    /// A length at 100% in pixels of this display.
    pub fn dpi_pixels(logical: i32, dpi: u32) -> i32 {
        (logical * dpi as i32 + 48) / 96
    }

    /// Left, top, width and height of the text in a window of this size.
    pub fn text_rect(width: i32, height: i32, dpi: u32) -> (i32, i32, i32, i32) {
        let (edge, top) = (dpi_pixels(EDGE, dpi), dpi_pixels(TOP, dpi));
        (
            edge,
            top,
            (width - 2 * edge).max(1),
            (height - top - edge).max(1),
        )
    }

    /// Left, top, right and bottom of the cross: on the right, where Windows has it.
    pub fn close_rect(width: i32, dpi: u32) -> (i32, i32, i32, i32) {
        let (edge, size) = (dpi_pixels(EDGE, dpi), dpi_pixels(CLOSE_SIZE, dpi));
        let left = (width - edge - size).max(0);
        (left, edge, left + size, edge + size)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Part {
        /// Which way: -1 is left or up, 1 is right or down.
        Edge(i32, i32),
        Close,
        Bar,
        Text,
    }

    /// What of the window is at this point of it.
    pub fn part_at(x: i32, y: i32, width: i32, height: i32, dpi: u32) -> Part {
        let edge = dpi_pixels(EDGE, dpi);
        let side = i32::from(x >= width - edge) - i32::from(x < edge);
        let end = i32::from(y >= height - edge) - i32::from(y < edge);
        let (left, top, right, bottom) = close_rect(width, dpi);
        if (side, end) != (0, 0) {
            Part::Edge(side, end)
        } else if (left..right).contains(&x) && (top..bottom).contains(&y) {
            Part::Close
        } else if y < dpi_pixels(TOP, dpi) {
            Part::Bar
        } else {
            Part::Text
        }
    }

    /// The cross and the rounded square behind it, as rows of 0x00RRGGBB from the top.
    /// Drawn by how much of each pixel is covered: GDI has no smooth lines or corners.
    pub fn close_pixels(size: i32, dpi: u32, paper: u32, back: u32, ink: u32) -> Vec<u32> {
        let scale = dpi as f32 / 96.0;
        let middle = size as f32 / 2.0;
        let (radius, half, thick) = (5.0 * scale, 4.0 * scale, 1.1 * scale);
        let mix = |under: u32, over: u32, cover: f32| {
            let part = |shift: u32| {
                let (a, b) = ((under >> shift) & 0xFF, (over >> shift) & 0xFF);
                ((a as f32 + (b as f32 - a as f32) * cover).round() as u32) << shift
            };
            part(16) | part(8) | part(0)
        };
        // How much of a pixel is inside, by its distance from the outline.
        let cover = |distance: f32| (0.5 - distance).clamp(0.0, 1.0);
        let mut pixels = Vec::with_capacity((size * size) as usize);
        for row in 0..size {
            for column in 0..size {
                // From the middle, and one corner for all four: the same on every side.
                let x = (column as f32 + 0.5 - middle).abs();
                let y = (row as f32 + 0.5 - middle).abs();
                let (cx, cy) = (x - (middle - radius), y - (middle - radius));
                let square = cx.max(0.0).hypot(cy.max(0.0)) + cx.max(cy).min(0.0) - radius;
                let along = ((x + y) / 2.0).min(half);
                let line = (x - along).hypot(y - along) - thick / 2.0;
                pixels.push(mix(mix(paper, back, cover(square)), ink, cover(line)));
            }
        }
        pixels
    }

    /// Whole notches of the wheel, and what is left for the next turn. A fine wheel sends parts of one.
    pub fn wheel_notches(rest: i32, delta: i32) -> (i32, i32) {
        const NOTCH: i32 = 120;
        let total = rest + delta;
        (total / NOTCH, total % NOTCH)
    }

    pub type WorkRect = (i32, i32, i32, i32);

    /// Ensures the memo window has at least a 40x40 corner inside some monitor work area;
    /// otherwise centers it on the primary monitor, as large as it is first opened at `dpi`.
    pub fn place_on_monitors(
        saved: Option<WinMemoRect>,
        dpi: u32,
        works: &[WorkRect],
        primary: WorkRect,
    ) -> WinMemoRect {
        if let Some(r) = saved.map(WinMemoRect::sanitized) {
            let overlaps = works.iter().any(|&(wl, wt, wr, wb)| {
                let left = wl.max(r.x);
                let right = wr.min(r.x.saturating_add(r.width));
                let top = wt.max(r.y);
                let bottom = wb.min(r.y.saturating_add(r.height));
                (right - left) >= 40 && (bottom - top) >= 40
            });
            if overlaps {
                return r;
            }
        }
        let (pl, pt, pr, pb) = primary;
        let pw = (pr - pl).max(MIN_W);
        let ph = (pb - pt).max(MIN_H);
        let w = dpi_pixels(DEFAULT_W, dpi).min(pw);
        let h = dpi_pixels(DEFAULT_H, dpi).min(ph);
        WinMemoRect {
            x: pl + (pw - w) / 2,
            y: pt + (ph - h) / 2,
            width: w,
            height: h,
        }
    }

    /// `rect` within the largest size, its top left corner kept. One that is then seen on no monitor goes where
    /// `place_on_monitors` puts a window off the screen.
    pub fn cap_on_monitors(
        rect: WinMemoRect,
        dpi: u32,
        works: &[WorkRect],
        primary: WorkRect,
    ) -> WinMemoRect {
        place_on_monitors(Some(rect.capped(dpi)), dpi, works, primary)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::win_helpers::{
        MIN_H, MIN_W, Part, WinMemoRect, WorkRect, cap_on_monitors, close_pixels, close_rect,
        dpi_pixels, part_at, place_on_monitors, text_rect, to_crlf, to_lf, wheel_notches,
        win_ctrl_zoom,
    };
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::time::Duration;

    use tauri::{AppHandle, Manager};
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CLOAKED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmGetWindowAttribute,
        DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW,
        CreateSolidBrush, DEFAULT_PITCH, DEFAULT_QUALITY, DIB_RGB_COLORS, DeleteObject, EndPaint,
        EnumDisplayMonitors, FF_DONTCARE, FW_NORMAL, FillRect, GetMonitorInfoW, HBRUSH, HDC, HFONT,
        HGDIOBJ, HMONITOR, InvalidateRect, MONITORINFO, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
        SHIFTJIS_CHARSET, SetBkColor, SetDIBitsToDevice, SetTextColor,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
    use windows::Win32::UI::Controls::{
        EM_GETSEL, EM_LINESCROLL, EM_REPLACESEL, EM_SCROLL, EM_SETLIMITTEXT, EM_SETMARGINS,
        EM_SETSEL, WM_MOUSELEAVE,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
        TrackMouseEvent, VK_CONTROL, VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, CreateWindowExW, DefWindowProcW, EC_LEFTMARGIN, EC_RIGHTMARGIN, EN_CHANGE,
        ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, EVENT_SYSTEM_FOREGROUND, GW_HWNDNEXT,
        GWL_EXSTYLE, GWLP_WNDPROC, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindow,
        GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT,
        HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_TOPMOST, IDC_ARROW, IsIconic, IsWindow,
        IsWindowVisible, LoadCursorW, MINMAXINFO, MONITORINFOF_PRIMARY, MoveWindow,
        RegisterClassExW, SB_PAGEDOWN, SB_PAGEUP, SPI_GETWHEELSCROLLLINES, SW_HIDE, SW_SHOW,
        SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
        SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW,
        WA_INACTIVE, WINEVENT_OUTOFCONTEXT, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE,
        WM_COMMAND, WM_CTLCOLOREDIT, WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE,
        WM_GETMINMAXINFO, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST,
        WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SIZE, WNDCLASSEXW, WNDPROC, WS_CAPTION, WS_CHILD,
        WS_CLIPCHILDREN, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
        WS_VISIBLE,
    };
    use windows::core::{BOOL, PCWSTR};

    const SAVE_DELAY: Duration = Duration::from_millis(800);
    const CLASS_NAME: &str = "PattyMemoWindow";
    /// `#FFFCEE` in Win32 COLORREF (`0x00BBGGRR`).
    const PAPER_COLOR: COLORREF = COLORREF(0x00EE_FCFF);
    /// `#3D3118` in Win32 COLORREF (`0x00BBGGRR`).
    const TEXT_COLOR: COLORREF = COLORREF(0x0018_313D);
    // For the cross, as 0xRRGGBB. The orange is the accent of the app (styles.css).
    const PAPER: u32 = 0xFF_FCEE;
    const INK: u32 = 0x3D_3118;
    const HOVER: u32 = 0xF2_601F;
    const PRESSED: u32 = 0xD2_4E12;

    struct Ctx {
        app: AppHandle,
        path: PathBuf,
        rect_path: PathBuf,
        memo: Mutex<Memo>,
        /// Held while writing. True while the file holds a memo that could not be read.
        write: Mutex<bool>,
        /// Whether the file is being replaced from outside: changed only while `write` is locked.
        held: AtomicBool,
        edits: AtomicU64,
    }

    static CTX: OnceLock<Ctx> = OnceLock::new();
    static CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

    struct Ui {
        hwnd: HWND,
        edit: HWND,
        bg_brush: HBRUSH,
        font: HFONT,
        prev_foreground: Option<HWND>,
    }

    thread_local! {
        static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
        static ORIG_EDIT_PROC: Cell<isize> = const { Cell::new(0) };
        static SUPPRESS_CHANGE: Cell<bool> = const { Cell::new(false) };
        static IME_COMPOSING: Cell<bool> = const { Cell::new(false) };
        static WHEEL_REST: Cell<i32> = const { Cell::new(0) };
        /// While the button of the mouse that went down on the cross is held: whether it is still over it.
        static CLOSING: Cell<Option<bool>> = const { Cell::new(None) };
        static OVER_CLOSE: Cell<bool> = const { Cell::new(false) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn lock(c: &Ctx) -> MutexGuard<'_, Memo> {
        c.memo.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn init(app: &AppHandle, dir: &Path) {
        let path = dir.join("memo.json");
        let rect_path = dir.join("memo-window.json");
        let (mut memo, unread) = read_memo(&path);
        let unread_message = unread.then(|| unread_message(&path));
        memo.size = clamp_size(memo.size);
        memo.text = clamp_text(&memo.text);
        let on = memo.on;
        let _ = CTX.set(Ctx {
            app: app.clone(),
            path,
            rect_path,
            memo: Mutex::new(memo),
            write: Mutex::new(unread),
            held: AtomicBool::new(false),
            edits: AtomicU64::new(0),
        });
        if let Some(unread) = unread_message {
            tell(app, &unread);
        }
        if on {
            update(false);
        }
    }

    fn is_on() -> bool {
        CTX.get().is_some_and(|c| lock(c).on)
    }

    pub fn toggle() -> Result<(), String> {
        set_on(!is_on())
    }

    fn set_on(on: bool) -> Result<(), String> {
        let c = CTX
            .get()
            .ok_or_else(|| t("フロートメモの準備ができていません").to_string())?;
        lock(c).on = on;
        save_later();
        update(on);
        Ok(())
    }

    /// After the file was replaced from outside: what is in memory is not written over it any more.
    pub fn forget_edits() {
        if let Some(c) = CTX.get() {
            c.edits.store(0, Ordering::SeqCst);
        }
    }

    /// Before the file is replaced from outside: saves what is not in it yet, and nothing after that. False when that
    /// failed and nothing is held.
    pub fn hold_saves() -> bool {
        let Some(c) = CTX.get() else { return true };
        let mut unread = c.write.lock().unwrap_or_else(|p| p.into_inner());
        if c.edits.load(Ordering::SeqCst) > 0 && !write(c, &mut unread) {
            return false;
        }
        c.held.store(true, Ordering::SeqCst);
        true
    }

    /// The file was not replaced after all: saves what changed meanwhile.
    pub fn resume_saves() {
        if let Some(c) = CTX.get() {
            {
                let _write = c.write.lock().unwrap_or_else(|p| p.into_inner());
                c.held.store(false, Ordering::SeqCst);
            }
            flush();
        }
    }

    pub fn flush() -> bool {
        match CTX.get() {
            Some(c) if c.edits.load(Ordering::SeqCst) > 0 => write_now(c),
            _ => true,
        }
    }

    fn save_later() {
        let Some(c) = CTX.get() else { return };
        let edit = c.edits.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = std::thread::Builder::new()
            .name("patty-memo-save".into())
            .spawn(move || {
                std::thread::sleep(SAVE_DELAY);
                if c.edits.load(Ordering::SeqCst) == edit {
                    write_now(c);
                }
            });
    }

    fn write_now(c: &Ctx) -> bool {
        let mut unread = c.write.lock().unwrap_or_else(|p| p.into_inner());
        write(c, &mut unread)
    }

    /// With `Ctx::write` locked by the caller.
    fn write(c: &Ctx, unread: &mut bool) -> bool {
        if c.held.load(Ordering::SeqCst) {
            return false;
        }
        let snapshot = lock(c).clone();
        report_save(&c.app, save_memo(&c.path, &snapshot, unread))
    }

    fn load_window_rect(c: &Ctx) -> Option<WinMemoRect> {
        let raw = std::fs::read(&c.rect_path).ok()?;
        serde_json::from_slice::<WinMemoRect>(&raw).ok()
    }

    fn save_window_rect(c: &Ctx, hwnd: HWND) {
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
            return;
        }
        let rect = WinMemoRect {
            x: rc.left,
            y: rc.top,
            width: rc.right - rc.left,
            height: rc.bottom - rc.top,
        }
        .sanitized();
        if let Ok(raw) = serde_json::to_vec_pretty(&rect)
            && let Err(e) = crate::write_atomic(&c.rect_path, &raw)
        {
            eprintln!("Patty: could not save memo-window.json: {e}");
        }
    }

    fn monitor_work_areas() -> (Vec<WorkRect>, WorkRect) {
        struct Collect {
            works: Vec<WorkRect>,
            primary: Option<WorkRect>,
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
                let r = (
                    info.rcWork.left,
                    info.rcWork.top,
                    info.rcWork.right,
                    info.rcWork.bottom,
                );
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
            .unwrap_or((0, 0, 1920, 1080));
        (collect.works, primary)
    }

    fn window_dpi(hwnd: HWND) -> u32 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 { 96 } else { dpi }
    }

    fn client_size(hwnd: HWND) -> (i32, i32) {
        let mut rc = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut rc) };
        (rc.right, rc.bottom)
    }

    fn lay_out(hwnd: HWND) {
        let Some(edit) = UI.with_borrow(|slot| slot.as_ref().map(|u| u.edit)) else {
            return;
        };
        let (width, height) = client_size(hwnd);
        let (x, y, w, h) = text_rect(width, height, window_dpi(hwnd));
        unsafe {
            let _ = MoveWindow(edit, x, y, w, h, true);
            // The cross moves with the right side.
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }

    /// The point of a mouse message. Signed: it can be left of or above the window or the first display.
    fn point_of(lparam: LPARAM) -> (i32, i32) {
        (
            i32::from(lparam.0 as i16),
            i32::from((lparam.0 >> 16) as i16),
        )
    }

    fn on_close(hwnd: HWND, lparam: LPARAM) -> bool {
        let (x, y) = point_of(lparam);
        let (width, height) = client_size(hwnd);
        part_at(x, y, width, height, window_dpi(hwnd)) == Part::Close
    }

    fn redraw_close(hwnd: HWND) {
        let (left, top, right, bottom) = close_rect(client_size(hwnd).0, window_dpi(hwnd));
        let rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        let _ = unsafe { InvalidateRect(Some(hwnd), Some(&rect), false) };
    }

    fn set_closing(hwnd: HWND, closing: Option<bool>) {
        if CLOSING.replace(closing) != closing {
            redraw_close(hwnd);
        }
    }

    fn set_over_close(hwnd: HWND, over: bool) {
        if OVER_CLOSE.replace(over) == over {
            return;
        }
        redraw_close(hwnd);
        if over {
            // Asks to hear when the pointer leaves: around the cross is the part that moves the window.
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut track) };
        }
    }

    /// What the mouse does at this point of the screen: Windows moves and resizes by it.
    fn hit_test(hwnd: HWND, lparam: LPARAM) -> u32 {
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
            return HTCLIENT;
        }
        let (x, y) = point_of(lparam);
        let (width, height) = (rc.right - rc.left, rc.bottom - rc.top);
        match part_at(x - rc.left, y - rc.top, width, height, window_dpi(hwnd)) {
            Part::Edge(-1, -1) => HTTOPLEFT,
            Part::Edge(1, -1) => HTTOPRIGHT,
            Part::Edge(-1, 1) => HTBOTTOMLEFT,
            Part::Edge(1, 1) => HTBOTTOMRIGHT,
            Part::Edge(0, -1) => HTTOP,
            Part::Edge(0, _) => HTBOTTOM,
            Part::Edge(-1, _) => HTLEFT,
            Part::Edge(..) => HTRIGHT,
            Part::Bar => HTCAPTION,
            Part::Close | Part::Text => HTCLIENT,
        }
    }

    /// Only a cross. With the pointer on it, on an orange square.
    fn paint_close(hwnd: HWND, hdc: HDC) {
        let dpi = window_dpi(hwnd);
        let (left, top, right, _) = close_rect(client_size(hwnd).0, dpi);
        let size = right - left;
        let (back, ink) = match (CLOSING.get(), OVER_CLOSE.get()) {
            (Some(true), _) => (PRESSED, PAPER),
            (None, true) => (HOVER, PAPER),
            _ => (PAPER, INK),
        };
        let pixels = close_pixels(size, dpi, PAPER, back, ink);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // from the top
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            SetDIBitsToDevice(
                hdc,
                left,
                top,
                size as u32,
                size as u32,
                0,
                0,
                0,
                size as u32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            )
        };
    }

    /// Without a scroll bar the edit control does not follow the wheel.
    fn scroll(edit: HWND, wparam: WPARAM) {
        let delta = i32::from((wparam.0 >> 16) as i16);
        let (notches, rest) = wheel_notches(WHEEL_REST.get(), delta);
        WHEEL_REST.set(rest);
        let mut lines = 3u32;
        let _ = unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                Some((&mut lines as *mut u32).cast()),
                Default::default(),
            )
        };
        if lines == u32::MAX {
            // Set to a screen at a time.
            let page = if notches > 0 { SB_PAGEUP } else { SB_PAGEDOWN };
            for _ in 0..notches.unsigned_abs() {
                unsafe { SendMessageW(edit, EM_SCROLL, Some(WPARAM(page.0 as usize)), None) };
            }
        } else if notches != 0 {
            let down = -(notches as isize) * lines as isize;
            unsafe { SendMessageW(edit, EM_LINESCROLL, Some(WPARAM(0)), Some(LPARAM(down))) };
        }
    }

    /// Where the caret is in the edit control, in UTF-16 units.
    fn caret(edit: HWND) -> usize {
        let (mut start, mut end) = (0u32, 0u32);
        unsafe {
            SendMessageW(
                edit,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            );
        }
        end as usize
    }

    fn create_memo_font(hwnd: HWND, size_pt: f64) -> HFONT {
        let dpi = f64::from(window_dpi(hwnd));
        let height = -((size_pt * dpi / 72.0).round().max(1.0) as i32);
        let face = wide("Yu Gothic");
        unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                SHIFTJIS_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                DEFAULT_QUALITY,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                PCWSTR(face.as_ptr()),
            )
        }
    }

    fn apply_font(hwnd: HWND, edit: HWND, size_pt: f64) {
        let new_font = create_memo_font(hwnd, size_pt);
        if new_font.is_invalid() {
            return;
        }
        unsafe {
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(new_font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        let old_font = UI.with_borrow_mut(|slot| {
            slot.as_mut()
                .map(|ui| std::mem::replace(&mut ui.font, new_font))
        });
        if let Some(old) = old_font
            && !old.is_invalid()
        {
            let _ = unsafe { DeleteObject(HGDIOBJ(old.0)) };
        }
    }

    fn apply_margins(hwnd: HWND, edit: HWND) {
        // The edge of the window is beside it.
        let px = dpi_pixels(4, window_dpi(hwnd)) as usize;
        let lparam = ((px & 0xffff) << 16) | (px & 0xffff);
        unsafe {
            SendMessageW(
                edit,
                EM_SETMARGINS,
                Some(WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize)),
                Some(LPARAM(lparam as isize)),
            );
        }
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
                lpfnWndProc: Some(memo_wnd_proc),
                hInstance: hinst,
                hCursor: cursor,
                lpszClassName: PCWSTR(class_w.as_ptr()),
                ..Default::default()
            };
            let _ = unsafe { RegisterClassExW(&wc) };
        });
    }

    fn is_external_app_window(hwnd: HWND) -> bool {
        if hwnd.0.is_null()
            || !unsafe { IsWindowVisible(hwnd) }.as_bool()
            || unsafe { IsIconic(hwnd) }.as_bool()
        {
            return false;
        }
        let mut cloaked: u32 = 0;
        let dwm_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if dwm_ok.is_ok() && cloaked != 0 {
            return false;
        }
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err()
            || rc.right <= rc.left
            || rc.bottom <= rc.top
        {
            return false;
        }
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        if (ex & (WS_EX_TOOLWINDOW.0 as isize)) != 0 {
            return false;
        }
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
        let cls = String::from_utf16_lossy(&buf[..len]);
        !matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Progman"
                | "WorkerW"
                | "#32768"
        )
    }

    /// The main window, the WIP image or the settings of the display, where the user can see it.
    fn is_patty_page(c: &Ctx, hwnd: HWND) -> bool {
        c.app
            .webview_windows()
            .values()
            .any(|w| w.hwnd().is_ok_and(|own| own.0 == hwnd.0))
            && unsafe { IsWindowVisible(hwnd) }.as_bool()
            && !unsafe { IsIconic(hwnd) }.as_bool()
    }

    /// The window that gets the focus back when the memo closes: a page of Patty that was in front too.
    fn window_to_return_to(c: &Ctx) -> Option<HWND> {
        let front = unsafe { GetForegroundWindow() };
        if is_patty_page(c, front) {
            return Some(front);
        }
        external_foreground_window()
    }

    fn class_of(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn is_own_process(hwnd: HWND) -> bool {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid == std::process::id()
    }

    pub fn is_in_front() -> bool {
        let front = unsafe { GetForegroundWindow() };
        class_of(front) == CLASS_NAME && is_own_process(front)
    }

    /// The window that was in front last, other than the memo; 0 before the memo was first opened.
    static BEFORE_MEMO: AtomicIsize = AtomicIsize::new(0);

    fn note_front(hwnd: HWND) {
        if hwnd.0.is_null() || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return;
        }
        let class = class_of(hwnd);
        if super::is_passing_class(&class) {
            return;
        }
        // Of Patty, neither the memo nor a cheat sheet.
        let tool = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & (WS_EX_TOOLWINDOW.0 as isize);
        if is_own_process(hwnd) && (class == CLASS_NAME || tool != 0) {
            return;
        }
        BEFORE_MEMO.store(hwnd.0 as isize, Ordering::Relaxed);
    }

    unsafe extern "system" fn front_changed(
        _hook: HWINEVENTHOOK,
        _event: u32,
        hwnd: HWND,
        _object: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        note_front(hwnd);
    }

    /// From the first memo on, for as long as Patty runs. On the main thread, which gets the calls.
    fn watch_front() {
        note_front(unsafe { GetForegroundWindow() });
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(front_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            eprintln!("Patty: could not follow the app in front of the memo");
        }
    }

    /// The window that was used before the memo, as macOS keeps that app in front: a minimized one too, and one of
    /// Patty. When it is gone, the app behind the memo.
    pub fn window_before_memo() -> Option<HWND> {
        let hwnd = HWND(BEFORE_MEMO.load(Ordering::Relaxed) as *mut std::ffi::c_void);
        if !hwnd.0.is_null() && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return Some(hwnd);
        }
        external_foreground_window()
    }

    pub fn external_foreground_window() -> Option<HWND> {
        let fg = unsafe { GetForegroundWindow() };
        if is_external_app_window(fg) {
            return Some(fg);
        }
        // When opened from the system tray menu, focus is briefly on Patty's tray window or the
        // taskbar shell; walk Z-order to find the topmost real external app window behind it.
        let mut cur = fg;
        for _ in 0..64 {
            let Ok(next) = (unsafe { GetWindow(cur, GW_HWNDNEXT) }) else {
                break;
            };
            if next.0.is_null() {
                break;
            }
            if is_external_app_window(next) {
                return Some(next);
            }
            cur = next;
        }
        None
    }

    fn open_window(c: &Ctx, snapshot: &Memo) -> Option<Ui> {
        register_class();
        // A window closed in the middle of a conversion may never have heard that it ended.
        IME_COMPOSING.set(false);
        let (works, primary) = monitor_work_areas();
        let saved = load_window_rect(c);
        let rect = place_on_monitors(saved, 96, &works, primary);
        let class_w = wide(CLASS_NAME);
        let title_w = wide(t("フロートメモ"));
        let hinst = unsafe { GetModuleHandleW(None) }
            .map(|m| HINSTANCE(m.0))
            .unwrap_or_default();
        // Not seen (WM_NCCALCSIZE), but with them Windows gives it a shadow and lets it be resized.
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN;
        let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                style,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                None,
                None,
                Some(hinst),
                None,
            )
        }
        .ok()?;
        // Saved dimensions are physical pixels. The new window supplies the monitor DPI.
        let dpi = window_dpi(hwnd);
        // The size it opens with when there is none, or none that is seen, is that of a screen at 100%.
        let capped = match saved.filter(|r| r.sanitized() == rect) {
            Some(_) => cap_on_monitors(rect, dpi, &works, primary),
            None => place_on_monitors(None, dpi, &works, primary),
        };
        if capped != rect {
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    capped.x,
                    capped.y,
                    capped.width,
                    capped.height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
        // Windows 10 does not know it and leaves the corners square.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                std::ptr::from_ref(&DWMWCP_ROUND).cast(),
                std::mem::size_of_val(&DWMWCP_ROUND) as u32,
            )
        };

        let edit_class = wide("EDIT");
        let edit_style = WS_CHILD
            | WS_VISIBLE
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            );
        let edit = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(edit_class.as_ptr()),
                PCWSTR::null(),
                edit_style,
                0,
                0,
                1,
                1,
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
        }
        .ok()?;

        let bg_brush = unsafe { CreateSolidBrush(PAPER_COLOR) };
        let font = create_memo_font(hwnd, snapshot.size);
        unsafe {
            SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(0)), Some(LPARAM(0)));
            if !font.is_invalid() {
                SendMessageW(
                    edit,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(0)),
                );
            }
        }
        apply_margins(hwnd, edit);
        let orig_edit_proc = unsafe {
            SetWindowLongPtrW(
                edit,
                GWLP_WNDPROC,
                edit_wnd_proc as *const () as usize as isize,
            )
        };
        ORIG_EDIT_PROC.set(orig_edit_proc);

        SUPPRESS_CHANGE.set(true);
        let initial_w = wide(&to_crlf(&snapshot.text));
        let _ = unsafe { SetWindowTextW(edit, PCWSTR(initial_w.as_ptr())) };
        SUPPRESS_CHANGE.set(false);

        Some(Ui {
            hwnd,
            edit,
            bg_brush,
            font,
            prev_foreground: None,
        })
    }

    fn update(focus: bool) {
        let Some(c) = CTX.get() else { return };
        if let Err(e) = c.app.run_on_main_thread(move || {
            let snapshot = lock(c).clone();
            if !snapshot.on {
                let hide = UI.with_borrow_mut(|slot| {
                    let ui = slot.as_mut()?;
                    Some((ui.hwnd, ui.prev_foreground.take()))
                });
                if let Some((hwnd, prev)) = hide {
                    let front = unsafe { GetForegroundWindow() };
                    let in_use = is_external_app_window(front) || is_patty_page(c, front);
                    save_window_rect(c, hwnd);
                    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
                    // Hidden in the middle of a conversion, it may never hear that it ended.
                    IME_COMPOSING.set(false);
                    // Another app or a page of Patty already in front keeps the focus.
                    if !in_use
                        && let Some(prev) = prev
                        && unsafe { IsWindow(Some(prev)) }.as_bool()
                        && unsafe { IsWindowVisible(prev) }.as_bool()
                    {
                        let _ = unsafe { SetForegroundWindow(prev) };
                    }
                }
                return;
            }
            let prev = window_to_return_to(c);
            let exists = UI.with_borrow(|slot| slot.is_some());
            if !exists {
                let Some(opened) = open_window(c, &snapshot) else {
                    return;
                };
                watch_front();
                let hwnd = opened.hwnd;
                UI.with_borrow_mut(|slot| {
                    *slot = Some(opened);
                });
                lay_out(hwnd);
            }
            let handles = UI.with_borrow_mut(|slot| {
                let ui = slot.as_mut()?;
                if prev.is_some() {
                    ui.prev_foreground = prev;
                }
                Some((ui.hwnd, ui.edit))
            });
            if let Some((hwnd, edit)) = handles {
                let _ =
                    unsafe { ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE }) };
                if focus {
                    // Opened from the device, another app is in front: its keys would go on going there.
                    crate::menus::bring_to_front(hwnd);
                    let _ = unsafe { SetFocus(Some(edit)) };
                }
            }
        }) {
            eprintln!("Patty: could not update the memo: {e}");
        }
    }

    fn zoom(dir: Zoom) {
        let Some(c) = CTX.get() else { return };
        let next = {
            let mut m = lock(c);
            let next = zoomed(m.size, dir);
            if next == m.size {
                return;
            }
            m.size = next;
            next
        };
        let handles = UI.with_borrow(|slot| slot.as_ref().map(|ui| (ui.hwnd, ui.edit)));
        if let Some((hwnd, edit)) = handles {
            apply_font(hwnd, edit, next);
        }
        save_later();
    }

    unsafe extern "system" fn edit_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let orig = ORIG_EDIT_PROC.get();
        match msg {
            WM_MOUSEWHEEL => {
                scroll(hwnd, wparam);
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
                let alt = unsafe { GetKeyState(i32::from(VK_MENU.0)) } < 0;
                if ctrl && !alt {
                    let vk = (wparam.0 & 0xffff) as u16;
                    if vk == u16::from(b'W') {
                        let _ = set_on(false);
                        return LRESULT(0);
                    }
                    if vk == u16::from(b'A') {
                        unsafe {
                            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                        }
                        return LRESULT(0);
                    }
                    if let Some(dir) = win_ctrl_zoom(vk) {
                        zoom(dir);
                        return LRESULT(0);
                    }
                }
            }
            WM_CHAR => {
                let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
                let alt = unsafe { GetKeyState(i32::from(VK_MENU.0)) } < 0;
                // Suppress ding / control character insertion for Ctrl+W (0x17) and Ctrl+A (0x01).
                if ctrl && !alt && matches!(wparam.0, 0x01 | 0x17) {
                    return LRESULT(0);
                }
            }
            WM_IME_STARTCOMPOSITION => {
                IME_COMPOSING.set(true);
            }
            WM_IME_ENDCOMPOSITION => {
                IME_COMPOSING.set(false);
                let res = if orig != 0 {
                    let proc: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(orig) };
                    unsafe { CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
                } else {
                    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
                };
                handle_edit_change();
                return res;
            }
            _ => {}
        }
        if orig != 0 {
            let proc: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(orig) };
            unsafe { CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
        } else {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }

    unsafe extern "system" fn memo_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            // The whole window is ours to draw: no title bar, no frame.
            WM_NCCALCSIZE => LRESULT(0),
            WM_NCHITTEST => LRESULT(hit_test(hwnd, lparam) as isize),
            WM_GETMINMAXINFO => {
                // Without a title bar Windows would let it shrink to nothing.
                if let Some(info) = unsafe { (lparam.0 as *mut MINMAXINFO).as_mut() } {
                    let dpi = window_dpi(hwnd);
                    info.ptMinTrackSize.x = dpi_pixels(MIN_W, dpi);
                    info.ptMinTrackSize.y = dpi_pixels(MIN_H, dpi);
                    info.ptMaxTrackSize.x = dpi_pixels(WINDOW_MAX_W, dpi);
                    info.ptMaxTrackSize.y = dpi_pixels(WINDOW_MAX_H, dpi);
                }
                LRESULT(0)
            }
            WM_SIZE => {
                lay_out(hwnd);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                paint_close(hwnd, hdc);
                let _ = unsafe { EndPaint(hwnd, &ps) };
                LRESULT(0)
            }
            WM_LBUTTONDOWN if on_close(hwnd, lparam) => {
                unsafe { SetCapture(hwnd) };
                set_closing(hwnd, Some(true));
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let over = on_close(hwnd, lparam);
                set_over_close(hwnd, over);
                if CLOSING.get().is_some() {
                    set_closing(hwnd, Some(over));
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                set_over_close(hwnd, false);
                LRESULT(0)
            }
            WM_LBUTTONUP if CLOSING.get().is_some() => {
                set_closing(hwnd, None);
                let _ = unsafe { ReleaseCapture() };
                if on_close(hwnd, lparam) {
                    let _ = set_on(false);
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                set_closing(hwnd, None);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                if let Some(edit) = UI.with_borrow(|slot| slot.as_ref().map(|u| u.edit)) {
                    scroll(edit, wparam);
                }
                LRESULT(0)
            }
            WM_EXITSIZEMOVE => {
                if let Some(c) = CTX.get() {
                    save_window_rect(c, hwnd);
                }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                let state = (wparam.0 & 0xffff) as u32;
                if state != WA_INACTIVE {
                    // Windows does not tell a window of another app here.
                    let told = HWND(lparam.0 as *mut std::ffi::c_void);
                    let prev = if told.0.is_null() {
                        window_before_memo().unwrap_or_default()
                    } else {
                        told
                    };
                    if is_external_app_window(prev)
                        || CTX.get().is_some_and(|c| is_patty_page(c, prev))
                    {
                        UI.with_borrow_mut(|slot| {
                            if let Some(ui) = slot.as_mut() {
                                ui.prev_foreground = Some(prev);
                            }
                        });
                    }
                }
                LRESULT(0)
            }
            WM_SETFOCUS => {
                let edit = UI.with_borrow(|slot| slot.as_ref().map(|u| u.edit));
                if let Some(edit) = edit {
                    let _ = unsafe { SetFocus(Some(edit)) };
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let suggested = lparam.0 as *const RECT;
                if !suggested.is_null() {
                    let r = unsafe { *suggested };
                    let r = WinMemoRect {
                        x: r.left,
                        y: r.top,
                        width: r.right - r.left,
                        height: r.bottom - r.top,
                    }
                    .capped((wparam.0 & 0xffff) as u32);
                    let _ = unsafe {
                        SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            r.x,
                            r.y,
                            r.width,
                            r.height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    };
                }
                if let Some(c) = CTX.get() {
                    let size = lock(c).size;
                    let handles = UI.with_borrow(|slot| slot.as_ref().map(|u| (u.hwnd, u.edit)));
                    if let Some((h, edit)) = handles {
                        apply_font(h, edit, size);
                        apply_margins(h, edit);
                        lay_out(h);
                    }
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => {
                let brush = UI.with_borrow(|slot| slot.as_ref().map(|u| u.bg_brush));
                if let Some(brush) = brush {
                    let hdc = HDC(wparam.0 as *mut std::ffi::c_void);
                    let mut rc = RECT::default();
                    if unsafe { GetClientRect(hwnd, &mut rc) }.is_ok() {
                        let _ = unsafe { FillRect(hdc, &rc, brush) };
                        return LRESULT(1);
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_CTLCOLOREDIT => {
                let brush = UI.with_borrow(|slot| slot.as_ref().map(|u| u.bg_brush));
                if let Some(brush) = brush {
                    let hdc = HDC(wparam.0 as *mut std::ffi::c_void);
                    unsafe {
                        SetTextColor(hdc, TEXT_COLOR);
                        SetBkColor(hdc, PAPER_COLOR);
                    }
                    return LRESULT(brush.0 as isize);
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_COMMAND => {
                let code = ((wparam.0 >> 16) & 0xffff) as u32;
                if code == EN_CHANGE && !SUPPRESS_CHANGE.get() {
                    handle_edit_change();
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = set_on(false);
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn handle_edit_change() {
        if SUPPRESS_CHANGE.get() || IME_COMPOSING.get() {
            return;
        }
        let edit = UI.with_borrow(|slot| slot.as_ref().map(|u| u.edit));
        if let (Some(edit), Some(c)) = (edit, CTX.get()) {
            let len = unsafe { GetWindowTextLengthW(edit) };
            let mut buf = vec![0u16; (len.max(0) as usize) + 1];
            let copied = if len > 0 {
                (unsafe { GetWindowTextW(edit, &mut buf) }) as usize
            } else {
                0
            };
            let raw = &buf[..copied];
            if let Some(cut) = excess_before(raw, caret(edit)) {
                // Cuts what was just typed or pasted beyond the limit. Sends EN_CHANGE
                // again, and the shorter text is kept then.
                let empty = [0u16];
                unsafe {
                    SendMessageW(
                        edit,
                        EM_SETSEL,
                        Some(WPARAM(cut.start)),
                        Some(LPARAM(cut.end as isize)),
                    );
                    SendMessageW(
                        edit,
                        EM_REPLACESEL,
                        Some(WPARAM(0)),
                        Some(LPARAM(empty.as_ptr() as isize)),
                    );
                }
                return;
            }
            lock(c).text = to_lf(&String::from_utf16_lossy(raw));
            save_later();
        }
    }
}

/// Tells the name the file gets at the first save (`keep_unread`), when there is one for it.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn unread_message(path: &std::path::Path) -> String {
    let failed = t("フロートメモの内容を読み込めませんでした");
    match free_name(path) {
        Ok(bak) => {
            let name = bak.file_name().unwrap_or_default().to_string_lossy();
            tf!("{failed}。以前のデータは「{name}」として残ります"; failed = failed, name = name)
        }
        Err(_) => failed.into(),
    }
}

/// Moves the file to a name that is not used yet, so nothing saved later replaces it.
fn set_aside(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::rename(path, free_name(path)?)
}

fn free_name(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    for n in 1..100 {
        let bak = path.with_extension(format!("json.broken-{n:02}.bak"));
        if !bak.try_exists()? {
            return Ok(bak);
        }
    }
    Err(std::io::Error::other(t(
        "バックアップしたファイルが多すぎます",
    )))
}

/// What the file holds, or None without one. Something else may have it open just now: it is tried again for a moment.
fn read_patiently(path: &std::path::Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Ok(raw) => return Ok(Some(raw)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) if tries < 3 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Before a save: moves what could not be read (`unread`) out of the way. Nothing may be saved while that fails.
pub(crate) fn keep_unread(path: &std::path::Path, unread: &mut bool) -> Result<(), String> {
    if *unread {
        match set_aside(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(
                    tf!("読み込めなかったファイルのバックアップを作成できませんでした: {e}"; e = e),
                );
            }
            _ => *unread = false,
        }
    }
    Ok(())
}

/// What is in the file, and whether the file still holds something that could not be read.
pub(crate) fn read_or_default<T: Default + serde::de::DeserializeOwned>(
    path: &std::path::Path,
) -> (T, bool) {
    let read = match read_patiently(path) {
        Ok(None) => return (T::default(), false),
        Ok(Some(raw)) => serde_json::from_slice(&raw).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    match read {
        Ok(value) => (value, false),
        Err(why) => {
            eprintln!(
                "Patty: could not read {}, starting without it: {why}",
                path.display()
            );
            (T::default(), true)
        }
    }
}

/// The memo, and whether the file still holds one that could not be read.
fn read_memo(path: &std::path::Path) -> (Memo, bool) {
    read_or_default(path)
}

fn save_memo(path: &std::path::Path, memo: &Memo, unread: &mut bool) -> Result<(), String> {
    keep_unread(path, unread)?;
    let raw = serde_json::to_vec_pretty(memo).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::File::create(&tmp)
        .and_then(|mut file| {
            std::io::Write::write_all(&mut file, &raw).and_then(|()| file.sync_all())
        })
        .and_then(|()| crate::replace_file(&tmp, path))
        .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn tell(app: &tauri::AppHandle, message: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    app.dialog()
        .message(message)
        .title("Patty")
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}

/// Tells once, until saving works again. Returns whether it was saved.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn report_save(app: &tauri::AppHandle, saved: Result<(), String>) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static TOLD: AtomicBool = AtomicBool::new(false);
    let ok = saved.is_ok();
    match saved {
        Ok(()) => TOLD.store(false, Ordering::SeqCst),
        Err(e) => {
            eprintln!("Patty: could not save the memo: {e}");
            if !TOLD.swap(true, Ordering::SeqCst) {
                tell(app, &tf!("メモを保存できませんでした。\n{e}"; e = e));
            }
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::win_helpers::{Part, close_pixels, close_rect, part_at, text_rect, wheel_notches};
    use super::win_helpers::{
        WinMemoRect, cap_on_monitors, place_on_monitors, to_crlf, to_lf, win_ctrl_zoom,
    };
    use super::*;

    #[test]
    fn the_desktop_counts_as_used_but_not_the_taskbar() {
        assert!(is_passing_class("Shell_TrayWnd"));
        assert!(is_passing_class("XamlExplorerHostIslandWindow"));
        assert!(!is_passing_class("Progman"));
        assert!(!is_passing_class("CabinetWClass"));
    }

    #[test]
    fn mac_memo_frame_caps_dimensions_and_keeps_top_left() {
        for (w, h, expected_w, expected_h) in [
            (800.0, 700.0, 600.0, 440.0),
            (800.0, 300.0, 600.0, 300.0),
            (400.0, 700.0, 400.0, 440.0),
            (600.0, 440.0, 600.0, 440.0),
            (360.0, 260.0, 360.0, 260.0),
        ] {
            let (x, y, width, height) = clamp_mac_frame(-100.0, 50.0, w, h);
            assert_eq!((width, height), (expected_w, expected_h));
            assert_eq!(x, -100.0);
            assert_eq!(y + height, 50.0 + h);
        }
    }

    #[test]
    fn windows_memo_frame_caps_dimensions_at_monitor_dpi() {
        for (dpi, max_w, max_h) in [
            (96, 600, 440),
            (120, 750, 550),
            (144, 900, 660),
            (192, 1200, 880),
        ] {
            for (w, h, expected_w, expected_h) in [
                (max_w + 100, max_h + 100, max_w, max_h),
                (max_w + 100, 260, max_w, 260),
                (360, max_h + 100, 360, max_h),
                (max_w, max_h, max_w, max_h),
                (360, 260, 360, 260),
            ] {
                let rect = WinMemoRect {
                    x: -100,
                    y: 50,
                    width: w,
                    height: h,
                };
                let capped = rect.capped(dpi);
                assert_eq!((capped.width, capped.height), (expected_w, expected_h));
                assert_eq!((capped.x, capped.y), (rect.x, rect.y));
            }
        }
    }

    #[test]
    fn windows_memo_capped_out_of_sight_comes_back() {
        let primary = (0, 0, 1920, 1040);
        let rect = |x, y, width, height| WinMemoRect {
            x,
            y,
            width,
            height,
        };
        // Only the bottom right corner is on the screen: (saved, dpi, opened).
        for (saved, dpi, opened) in [
            (rect(-900, -700, 1000, 800), 96, rect(780, 390, 360, 260)),
            (rect(-900, -100, 1000, 800), 96, rect(780, 390, 360, 260)),
            (rect(-561, -400, 1000, 800), 96, rect(780, 390, 360, 260)),
            (rect(-560, -400, 1000, 800), 96, rect(-560, -400, 600, 440)),
            (rect(-700, -500, 1000, 800), 144, rect(-700, -500, 900, 660)),
            (rect(100, 50, 360, 260), 96, rect(100, 50, 360, 260)),
        ] {
            assert_eq!(
                place_on_monitors(Some(saved), 96, &[primary], primary),
                saved
            );
            assert_eq!(cap_on_monitors(saved, dpi, &[primary], primary), opened);
        }
        // Seen on a second monitor to the left.
        let works = [primary, (-1920, 0, 0, 1040)];
        assert_eq!(
            cap_on_monitors(rect(-900, 10, 1000, 800), 96, &works, primary),
            rect(-900, 10, 600, 440)
        );
    }

    #[test]
    fn zoom_keys_and_limits() {
        assert_eq!(zoom_key("+"), Some(Zoom::In));
        assert_eq!(zoom_key(";"), Some(Zoom::In));
        assert_eq!(zoom_key("-"), Some(Zoom::Out));
        assert_eq!(zoom_key("0"), Some(Zoom::Reset));
        assert_eq!(zoom_key("a"), None);

        let grown = (0..40).fold(SIZE_DEFAULT, |s, _| zoomed(s, Zoom::In));
        assert_eq!(grown, SIZE_MAX);
        let shrunk = (0..40).fold(grown, |s, _| zoomed(s, Zoom::Out));
        assert_eq!(shrunk, SIZE_MIN);
        // Rounding must not get stuck at the small end.
        assert!(zoomed(SIZE_MIN, Zoom::In) > SIZE_MIN);
        assert_eq!(zoomed(300.0, Zoom::Reset), SIZE_DEFAULT);
        assert_eq!(clamp_size(f64::NAN), SIZE_DEFAULT);
        assert_eq!((SIZE_MIN, SIZE_MAX, SIZE_DEFAULT), (12.0, 110.0, 18.0));
        assert_eq!(clamp_size(110.0), 110.0);
        assert_eq!(clamp_size(111.0), 110.0);
        assert_eq!(clamp_size(12.0), 12.0);
        assert_eq!(clamp_size(11.0), 12.0);
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn text_is_limited_to_200_characters() {
        assert_eq!(TEXT_MAX, 200);
        let full = "あ".repeat(200);
        assert_eq!(excess_before(&utf16(&full), 200), None);
        assert_eq!(clamp_text(&full), full);

        // One typed at the end, or in the middle: that one goes.
        let over = "あ".repeat(201);
        assert_eq!(excess_before(&utf16(&over), 201), Some(200..201));
        assert_eq!(excess_before(&utf16(&over), 50), Some(49..50));
        assert_eq!(clamp_text(&over), full);

        // A paste of 30 after 170: the last 10 of the paste go, the text after the caret stays.
        let pasted = format!("{}{}{}", "a".repeat(170), "b".repeat(30), "c".repeat(10));
        assert_eq!(excess_before(&utf16(&pasted), 200), Some(190..200));
        // Caret at the start: whatever is first goes.
        assert_eq!(excess_before(&utf16(&pasted), 0), Some(0..10));
    }

    #[test]
    fn line_breaks_and_emoji_count_as_one_character() {
        let crlf = format!("{}\r\n{}", "a".repeat(129), "b".repeat(70));
        assert_eq!(excess_before(&utf16(&crlf), 0), None);
        let over = format!("{crlf}c");
        let caret = utf16(&over).len();
        assert_eq!(excess_before(&utf16(&over), caret), Some(caret - 1..caret));
        // A break just typed at the limit goes whole, not half of it.
        let crlf_last = format!("{}\r\n", "a".repeat(200));
        assert_eq!(excess_before(&utf16(&crlf_last), 202), Some(200..202));

        assert!(has_room(&utf16(&"a".repeat(199)), 0..0));
        assert!(!has_room(&utf16(&"a".repeat(200)), 200..200));
        assert!(has_room(&utf16(&"a".repeat(200)), 10..11));
        assert!(!has_room(&utf16(&format!("{}\r\n", "a".repeat(199))), 0..0));

        let emoji = "😀".repeat(201);
        assert_eq!(excess_before(&utf16(&emoji), 402), Some(400..402));
        assert_eq!(clamp_text(&emoji), "😀".repeat(200));
    }

    #[test]
    fn memo_that_could_not_be_read_is_kept() {
        let dir = std::env::temp_dir().join(format!("patty-memo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("memo.json");
        assert_eq!(read_memo(&path), (Memo::default(), false));
        for (n, broken) in ["{ old", "{ older"].into_iter().enumerate() {
            std::fs::write(&path, broken).unwrap();
            let (memo, mut unread) = read_memo(&path);
            assert!(unread);
            let told = unread_message(&path);
            let name = format!("memo.json.broken-{:02}.bak", n + 1);
            assert!(told.ends_with(&format!("以前のデータは「{name}」として残ります")));
            save_memo(&path, &memo, &mut unread).unwrap();
            assert!(!unread);
            assert_eq!(read_memo(&path), (Memo::default(), false));
            let bak = dir.join(name);
            assert_eq!(std::fs::read_to_string(bak).unwrap(), broken);
        }
        // A folder in its place cannot be read either, whatever the permissions are.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(read_memo(&path).1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn memo_defaults_and_round_trip() {
        let m: Memo = serde_json::from_str("{}").unwrap();
        assert_eq!(m, Memo::default());
        let m = Memo {
            on: true,
            size: 200.0,
            text: "鬱\n\"引用\"".into(),
        };
        let raw = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Memo>(&raw).unwrap(), m);
    }

    #[test]
    fn windows_memo_zoom_newlines_and_rect_placement() {
        assert_eq!(win_ctrl_zoom(0xBB), Some(Zoom::In));
        assert_eq!(win_ctrl_zoom(0xBA), Some(Zoom::In));
        assert_eq!(win_ctrl_zoom(0x6B), Some(Zoom::In));
        assert_eq!(win_ctrl_zoom(0xBD), Some(Zoom::Out));
        assert_eq!(win_ctrl_zoom(0x6D), Some(Zoom::Out));
        assert_eq!(win_ctrl_zoom(0x30), Some(Zoom::Reset));
        assert_eq!(win_ctrl_zoom(0x60), Some(Zoom::Reset));
        assert_eq!(win_ctrl_zoom(0x41), None);

        assert_eq!(to_crlf("a\nb\r\nc\rd"), "a\r\nb\r\nc\r\nd");
        assert_eq!(to_lf("a\r\nb\rc\nd"), "a\nb\nc\nd");

        let primary = (0, 0, 1920, 1040);
        let saved_ok = WinMemoRect {
            x: 100,
            y: 120,
            width: 420,
            height: 300,
        };
        assert_eq!(
            place_on_monitors(Some(saved_ok), 96, &[primary], primary),
            saved_ok
        );
        let saved_off = WinMemoRect {
            x: 4000,
            y: 120,
            width: 420,
            height: 300,
        };
        // Opened for the first time: as large to the eye at every scale.
        let first = place_on_monitors(None, 144, &[primary], primary);
        assert_eq!((first.x, first.y), (690, 325));
        assert_eq!((first.width, first.height), (540, 390));
        let rescued = place_on_monitors(Some(saved_off), 96, &[primary], primary);
        assert_eq!(rescued.width, 360);
        assert_eq!(rescued.height, 260);
        assert!(rescued.x >= 0 && rescued.y >= 0);
    }

    #[test]
    fn windows_memo_without_a_title_bar() {
        // (dpi, width, height): 100% and 150%.
        for (dpi, w, h) in [(96, 360, 260), (144, 540, 390)] {
            let s = |n: i32| n * dpi as i32 / 96;
            let at = |x, y| part_at(x, y, w, h, dpi);
            let (left, top, right, bottom) = close_rect(w, dpi);
            assert_eq!((right, top), (w - s(6), s(6)));
            assert_eq!(at(left, top), Part::Close);
            assert_eq!(at(right - 1, bottom - 1), Part::Close);
            assert_eq!(at(left - 1, top), Part::Bar);
            assert_eq!(at(right, top), Part::Edge(1, 0));
            assert_eq!(at(w - 1, 0), Part::Edge(1, -1));
            assert_eq!(at(0, h - 1), Part::Edge(-1, 1));
            assert_eq!(at(w / 2, 0), Part::Edge(0, -1));
            assert_eq!(at(w / 2, s(28) - 1), Part::Bar);
            // The text begins where the bar ends, and reaches the edges.
            let (x, y, tw, th) = text_rect(w, h, dpi);
            assert_eq!(at(x, y), Part::Text);
            assert_eq!(at(x + tw - 1, y + th - 1), Part::Text);
            assert_eq!(at(x + tw, y), Part::Edge(1, 0));
            assert_eq!(at(x, y + th), Part::Edge(0, 1));
        }
        // Too small for the text: still a size Windows takes.
        assert_eq!(text_rect(4, 4, 96), (6, 28, 1, 1));
    }

    #[test]
    fn the_cross_is_in_the_middle_of_its_square() {
        const PAPER: u32 = 0xFF_FCEE;
        const BACK: u32 = 0xF2_601F;
        for (size, dpi) in [(20, 96), (25, 120), (30, 144), (40, 192)] {
            let p = close_pixels(size, dpi, PAPER, BACK, 0);
            let at = |x: i32, y: i32| p[(y * size + x) as usize];
            for y in 0..size {
                for x in 0..size {
                    assert_eq!(at(x, y), at(size - 1 - x, y));
                    assert_eq!(at(x, y), at(y, x));
                }
            }
            assert_eq!(at(0, 0), PAPER);
            assert_eq!(at(size / 2, 1), BACK);
            // The lines meet in the middle.
            assert_ne!(at(size / 2, size / 2), BACK);
        }
    }

    #[test]
    fn a_fine_wheel_adds_up_to_notches() {
        assert_eq!(wheel_notches(0, 120), (1, 0));
        assert_eq!(wheel_notches(0, -240), (-2, 0));
        assert_eq!(wheel_notches(0, 50), (0, 50));
        assert_eq!(wheel_notches(50, 80), (1, 10));
        assert_eq!(wheel_notches(10, -50), (0, -40));
    }
}
