//! Leaving the app, for good or to be replaced by a newer version. The pages save first.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::runtime::Shared;
use crate::{WIP_WINDOW, diag_log, update, wip};

/// Quitting goes ahead even when a page does not answer.
const QUIT_WAIT: Duration = Duration::from_millis(1500);
/// An update can wait for another day, so it is called off instead.
const UPDATE_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Open,
    /// The pages are saving.
    Saving {
        id: u64,
        for_update: bool,
    },
    /// The app is being replaced; nothing may end it halfway.
    Installing,
    Leaving,
}

#[derive(PartialEq, Debug)]
enum Asked {
    Save(u64),
    Leave,
    /// Another quit or an update is under way.
    Busy,
}

#[derive(PartialEq, Debug)]
enum Answered {
    Leave,
    Install,
    /// The update was called off.
    Stay,
    /// An answer to something that is over.
    Late,
}

struct Quit {
    phase: Phase,
    last_id: u64,
}

impl Quit {
    fn ask(&mut self, for_update: bool) -> Asked {
        match self.phase {
            Phase::Open => {
                self.last_id += 1;
                self.phase = Phase::Saving {
                    id: self.last_id,
                    for_update,
                };
                Asked::Save(self.last_id)
            }
            Phase::Leaving if !for_update => Asked::Leave,
            _ => Asked::Busy,
        }
    }

    fn answer(&mut self, id: u64, saved: bool) -> Answered {
        let Phase::Saving {
            id: current,
            for_update,
        } = self.phase
        else {
            return Answered::Late;
        };
        if current != id {
            return Answered::Late;
        }
        let (phase, answered) = match (for_update, saved) {
            (false, _) => (Phase::Leaving, Answered::Leave),
            (true, true) => (Phase::Installing, Answered::Install),
            (true, false) => (Phase::Open, Answered::Stay),
        };
        self.phase = phase;
        answered
    }

    /// Whether it was still under way, and for an update.
    fn call_off(&mut self, id: u64) -> Option<bool> {
        match self.phase {
            Phase::Saving {
                id: current,
                for_update,
            } if current == id => {
                self.phase = Phase::Open;
                Some(for_update)
            }
            _ => None,
        }
    }
}

static QUIT: Mutex<Quit> = Mutex::new(Quit {
    phase: Phase::Open,
    last_id: 0,
});

fn quit() -> MutexGuard<'static, Quit> {
    QUIT.lock().unwrap_or_else(|p| p.into_inner())
}

/// What the main page gets with `app-before-quit`, and answers with `confirm_quit`.
#[derive(Clone, Copy, serde::Serialize)]
struct BeforeQuit {
    id: u64,
}

pub fn is_installing() -> bool {
    quit().phase == Phase::Installing
}

#[cfg(not(target_os = "windows"))]
pub fn is_leaving() -> bool {
    quit().phase == Phase::Leaving
}

/// Asks the pages to save (including text still being composed), then ends the app.
pub fn request(app: &AppHandle) {
    ask(app, false);
}

/// The same, then replaces the app. Called off when something could not be saved.
pub fn request_for_update(app: &AppHandle) {
    ask(app, true);
}

fn ask(app: &AppHandle, for_update: bool) {
    let asked = quit().ask(for_update);
    let id = match asked {
        Asked::Save(id) => id,
        Asked::Leave => {
            app.exit(0);
            return;
        }
        Asked::Busy => {
            if for_update {
                update::kept(app, true);
            }
            return;
        }
    };
    // The WIP picture first: the main page ends the app as soon as it answers.
    let ask_main = {
        let app = app.clone();
        move || {
            if app.get_webview_window("main").is_none() {
                answer(&app, id, true);
            } else if app
                .emit_to("main", "app-before-quit", BeforeQuit { id })
                .is_err()
            {
                answer(&app, id, false);
            }
        }
    };
    match app.get_webview_window(WIP_WINDOW) {
        Some(window) => {
            let ask = ask_main.clone();
            let handle = app.clone();
            // `false` when the page is saving a picture; before an update also when it asks about one that is not saved, or could not keep the edits.
            let kept = window.eval_with_callback(
                format!(
                    "window.dispatchEvent(new CustomEvent('wip-before-quit', {{ cancelable: true, detail: {{ update: {for_update} }} }}))"
                ),
                move |go| {
                    if go == "false" || wip::is_saving() {
                        call_off(&handle, id);
                    } else {
                        ask();
                    }
                },
            );
            if kept.is_err() {
                ask_main();
            }
        }
        None => ask_main(),
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(if for_update { UPDATE_WAIT } else { QUIT_WAIT });
        if answer(&app, id, false) {
            diag_log("quit_flush_timeout");
        }
    });
}

/// Returns false when the answer is late.
pub fn answer(app: &AppHandle, id: u64, saved: bool) -> bool {
    if wip::is_saving() {
        return call_off(app, id);
    }
    let answered = quit().answer(id, saved);
    match answered {
        Answered::Late => return false,
        Answered::Stay => update::kept(app, false),
        Answered::Leave => {
            if let Some(shared) = app.try_state::<Arc<Shared>>() {
                shared.stop_input();
            }
            app.exit(0);
        }
        Answered::Install => {
            let app = app.clone();
            // Away from the main thread: macOS may ask for a password.
            std::thread::spawn(move || install(&app));
        }
    }
    true
}

/// The picture being saved, or not saved yet, would be lost: stay, and show where it is.
fn call_off(app: &AppHandle, id: u64) -> bool {
    let called_off = quit().call_off(id);
    let Some(for_update) = called_off else {
        return false;
    };
    diag_log("quit_canceled_wip");
    if for_update {
        update::kept(app, true);
    }
    if let Some(wip) = app.get_webview_window(WIP_WINDOW)
        && let Err(e) = wip.unminimize().and_then(|()| wip.set_focus())
    {
        eprintln!("Patty: could not show the WIP window: {e}");
    }
    true
}

fn install(app: &AppHandle) {
    let shared = app
        .try_state::<Arc<Shared>>()
        .map(|state| state.inner().clone());
    // A picture can be saved from its own window until `is_installing` is true.
    let outcome = if wip::is_saving() {
        update::Outcome::Unsaved
    } else {
        if let Some(shared) = &shared {
            shared.stop_input();
        }
        update::install(app)
    };
    // Still here: the app goes on. Ready for it before the page hears about it.
    quit().phase = Phase::Open;
    if let Some(shared) = &shared {
        shared.resume_input();
    }
    update::tell_outcome(app, outcome);
}

/// The Quit of the Dock, and the one a Mac sends when it shuts down, end the app at once:
/// they are made to go the same way as ⌘Q.
#[cfg(target_os = "macos")]
pub fn watch_quit_events(app: &AppHandle) {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AnyThread, DefinedClass, class, define_class, msg_send, sel};

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "PattyQuitEvents"]
        #[ivars = AppHandle]
        struct QuitEvents;

        impl QuitEvents {
            #[unsafe(method(quit:withReplyEvent:))]
            fn quit(&self, _event: *mut AnyObject, _reply: *mut AnyObject) {
                diag_log("quit_event");
                request(self.ivars());
            }
        }
    );

    let this = QuitEvents::alloc().set_ivars(app.clone());
    let events: Retained<QuitEvents> = unsafe { msg_send![super(this), init] };
    let class = u32::from_be_bytes(*b"aevt");
    let id = u32::from_be_bytes(*b"quit");
    unsafe {
        let manager: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let _: () = msg_send![
            &*manager,
            setEventHandler: &*events,
            andSelector: sel!(quit:withReplyEvent:),
            forEventClass: class,
            andEventID: id,
        ];
    }
    // The manager does not keep it, and it is needed for as long as the app runs.
    std::mem::forget(events);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Quit {
        Quit {
            phase: Phase::Open,
            last_id: 0,
        }
    }

    #[test]
    fn quitting_goes_ahead_unsaved_but_an_update_does_not() {
        let mut q = open();
        assert_eq!(q.ask(false), Asked::Save(1));
        assert_eq!(q.answer(1, false), Answered::Leave);
        assert_eq!(q.ask(false), Asked::Leave);
        assert_eq!(q.ask(true), Asked::Busy);

        let mut q = open();
        assert_eq!(q.ask(true), Asked::Save(1));
        assert_eq!(q.answer(1, false), Answered::Stay);
        assert_eq!(q.ask(true), Asked::Save(2));
        assert_eq!(q.answer(2, true), Answered::Install);
    }

    #[test]
    fn nothing_ends_the_app_while_it_is_replaced() {
        let mut q = open();
        q.ask(true);
        // ⌘Q while the pages save for the update, and then while it is installed.
        assert_eq!(q.ask(false), Asked::Busy);
        assert_eq!(q.answer(1, true), Answered::Install);
        assert_eq!(q.ask(false), Asked::Busy);
        assert_eq!(q.answer(1, true), Answered::Late);
        assert_eq!(q.call_off(1), None);
    }

    #[test]
    fn an_update_does_not_take_over_a_quit_and_late_answers_are_dropped() {
        let mut q = open();
        q.ask(false);
        assert_eq!(q.ask(true), Asked::Busy);
        assert_eq!(q.call_off(1), Some(false));
        assert_eq!(q.answer(1, true), Answered::Late);
        assert_eq!(q.ask(true), Asked::Save(2));
        assert_eq!(q.answer(1, true), Answered::Late);
        assert_eq!(q.call_off(2), Some(true));
    }
}
