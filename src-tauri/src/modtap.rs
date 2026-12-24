//! Adds the modifiers held by Patty's hold actions to the user's own input (pen, mouse, trackpad,
//! keyboard) while a hold is active.
//!
//! Posting a lone ⌥ key-down is not enough for apps such as Photoshop or CLIP STUDIO PAINT: they
//! read the modifier flags carried by each mouse/pen event, and those flags come from the real
//! hardware state. So on macOS an event tap rewrites the flags of every incoming event while a
//! hold is active. Events Patty posts itself (marked with `sender::OWN_EVENT_MARK`) are left alone.
//!
//! Windows does not need this: modifiers sent with SendInput are part of the global key state.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::keymap::Modifier;

/// macOS modifier flag bits (`kCGEventFlagMask*`), kept here so the logic stays testable anywhere.
const FLAG_SHIFT: u64 = 0x0002_0000;
const FLAG_CONTROL: u64 = 0x0004_0000;
const FLAG_ALTERNATE: u64 = 0x0008_0000;
const FLAG_COMMAND: u64 = 0x0010_0000;

/// Flags of the modifiers currently held by hold actions (0 = none).
static HELD: AtomicU64 = AtomicU64::new(0);

pub fn flags_of(mods: &[Modifier]) -> u64 {
    mods.iter().fold(0, |acc, m| {
        acc | match m {
            Modifier::Shift => FLAG_SHIFT,
            Modifier::Ctrl => FLAG_CONTROL,
            Modifier::Alt => FLAG_ALTERNATE,
            Modifier::Cmd => FLAG_COMMAND,
        }
    })
}

/// Called by the runtime whenever the set of held modifiers may have changed.
pub fn set_held(mods: &[Modifier]) {
    HELD.store(flags_of(mods), Ordering::Relaxed);
}

pub fn held() -> Vec<Modifier> {
    let now = HELD.load(Ordering::Relaxed);
    Modifier::ALL
        .into_iter()
        .filter(|m| now & flags_of(&[*m]) != 0)
        .collect()
}

/// The flags an incoming event should carry. `None` = leave the event as it is.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn merged_flags(event_flags: u64, held: u64, own_event: bool) -> Option<u64> {
    if held == 0 || own_event || event_flags & held == held {
        return None;
    }
    Some(event_flags | held)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::AtomicUsize;
    use std::thread;
    use std::time::Duration;

    use core_foundation::base::TCFType;
    use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
    use core_graphics::event::{
        CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
        CGEventType, CallbackResult, EventField,
    };

    use crate::sender;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventTapEnable(tap: *const c_void, enable: bool);
    }

    /// The tap's mach port, so the callback can switch the tap back on when macOS disables it.
    static TAP_PORT: AtomicUsize = AtomicUsize::new(0);

    const EVENTS: [CGEventType; 15] = [
        CGEventType::KeyDown,
        CGEventType::KeyUp,
        CGEventType::FlagsChanged,
        CGEventType::LeftMouseDown,
        CGEventType::LeftMouseUp,
        CGEventType::LeftMouseDragged,
        CGEventType::RightMouseDown,
        CGEventType::RightMouseUp,
        CGEventType::RightMouseDragged,
        CGEventType::OtherMouseDown,
        CGEventType::OtherMouseUp,
        CGEventType::OtherMouseDragged,
        CGEventType::MouseMoved,
        CGEventType::ScrollWheel,
        CGEventType::TabletPointer,
    ];

    fn callback(etype: CGEventType, event: &core_graphics::event::CGEvent) -> CallbackResult {
        if matches!(
            etype,
            CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
        ) {
            let port = TAP_PORT.load(Ordering::Relaxed);
            if port != 0 {
                unsafe { CGEventTapEnable(port as *const c_void, true) };
            }
            return CallbackResult::Keep;
        }
        let held = HELD.load(Ordering::Relaxed);
        if held == 0 {
            return CallbackResult::Keep;
        }
        let own = event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA)
            == sender::OWN_EVENT_MARK;
        if let Some(flags) = merged_flags(event.get_flags().bits(), held, own) {
            event.set_flags(CGEventFlags::from_bits_retain(flags));
        }
        CallbackResult::Keep
    }

    /// Starts the tap on its own thread. Creating it needs the Accessibility permission, so it
    /// retries every 2 seconds until the permission is given.
    pub fn start() {
        let spawned = thread::Builder::new().name("patty-modtap".into()).spawn(|| loop {
            if !sender::is_trusted() {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            let tap = CGEventTap::new(
                CGEventTapLocation::Session,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                EVENTS.to_vec(),
                |_proxy, etype, event| callback(etype, event),
            );
            let Ok(tap) = tap else {
                eprintln!("Patty: 修飾キーを重ねる仕組み (イベントタップ) を作れませんでした。2 秒後にやり直します");
                thread::sleep(Duration::from_secs(2));
                continue;
            };
            let Ok(source) = tap.mach_port().create_runloop_source(0) else {
                eprintln!("Patty: イベントタップの run loop source を作れませんでした");
                return;
            };
            TAP_PORT.store(tap.mach_port().as_concrete_TypeRef() as usize, Ordering::Relaxed);
            CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
            tap.enable();
            CFRunLoop::run_current();
            // run_current only returns if the run loop is stopped; keep the tap alive until then.
            TAP_PORT.store(0, Ordering::Relaxed);
            drop(tap);
            return;
        });
        if let Err(e) = spawned {
            eprintln!("Patty: イベントタップのスレッドを始められませんでした: {e}");
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn start() {}
}

pub use imp::start;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags() {
        assert_eq!(flags_of(&[]), 0);
        assert_eq!(
            flags_of(&[Modifier::Alt, Modifier::Shift]),
            FLAG_ALTERNATE | FLAG_SHIFT
        );
    }

    #[test]
    fn merging() {
        let alt = FLAG_ALTERNATE;
        // Nothing held: leave events alone.
        assert_eq!(merged_flags(0, 0, false), None);
        // A pen drag while ⌥ is held gets ⌥ added, keeping its own flags.
        assert_eq!(merged_flags(FLAG_SHIFT, alt, false), Some(FLAG_SHIFT | alt));
        // Already carries the flag: no rewrite.
        assert_eq!(merged_flags(alt, alt, false), None);
        // Patty's own events are left as they are.
        assert_eq!(merged_flags(0, alt, true), None);
    }
}
