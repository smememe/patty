//! B-03: a click at a recorded point is kept as "which display, and where from its top-left
//! corner", so that it still lands on the same spot after the displays are rearranged.

use crate::config::MouseDisplay;
use crate::i18n::t;

/// Nothing is clicked and nothing is shown for these; the reason goes to the log only.
pub const DISPLAY_MISSING: &str = "実行できませんでした。設定時のモニターを接続するか、クリックする位置をもう一度設定してください";

/// The display that holds a global point, with the point as seen from its top-left corner.
pub fn locate(displays: &[MouseDisplay], x: f64, y: f64) -> Option<(MouseDisplay, f64, f64)> {
    displays
        .iter()
        .find(|d| x >= d.x && x < d.x + d.w && y >= d.y && y < d.y + d.h)
        .map(|d| (*d, x - d.x, y - d.y))
}

/// The display of today that a recorded one stands for: the same size in pixels, and of two of
/// the same size the one nearer to where it was. None when it is not connected or its
/// resolution has changed.
pub fn find(recorded: &MouseDisplay, displays: &[MouseDisplay]) -> Option<MouseDisplay> {
    let far = |d: &MouseDisplay| (d.x - recorded.x).powi(2) + (d.y - recorded.y).powi(2);
    displays
        .iter()
        .filter(|d| d.w == recorded.w && d.h == recorded.h)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .copied()
}

/// The global point of a recorded one, or why nothing is clicked.
pub fn global_point(
    x: f64,
    y: f64,
    recorded: Option<&MouseDisplay>,
    displays: &[MouseDisplay],
) -> Result<(f64, f64), String> {
    match recorded {
        // Recorded before displays were kept: a point of the whole desktop.
        None => Ok((x, y)),
        Some(r) => find(r, displays)
            // A point off its display (a file edited by hand) would land on the one next to it.
            .filter(|d| x >= 0.0 && x < d.w && y >= 0.0 && y < d.h)
            .map(|d| (d.x + x, d.y + y))
            .ok_or_else(|| t(DISPLAY_MISSING).to_string()),
    }
}

/// Whether an error of a run is one of those that stay out of sight (a macro puts its step
/// number in front, so the text is looked for inside).
pub fn is_quiet(error: &str) -> bool {
    error.contains(t(DISPLAY_MISSING))
}

#[cfg(target_os = "macos")]
pub fn all() -> Vec<MouseDisplay> {
    use core_graphics::display::CGDisplay;
    CGDisplay::active_displays()
        .unwrap_or_default()
        .into_iter()
        .map(|id| {
            let b = CGDisplay::new(id).bounds();
            MouseDisplay {
                x: b.origin.x,
                y: b.origin.y,
                w: b.size.width,
                h: b.size.height,
            }
        })
        .collect()
}

#[cfg(target_os = "windows")]
pub fn all() -> Vec<MouseDisplay> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows::core::BOOL;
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
            let r = info.rcMonitor;
            let found = unsafe { &mut *(lparam.0 as *mut Vec<MouseDisplay>) };
            found.push(MouseDisplay {
                x: f64::from(r.left),
                y: f64::from(r.top),
                w: f64::from(r.right - r.left),
                h: f64::from(r.bottom - r.top),
            });
        }
        BOOL(1)
    }
    let mut found: Vec<MouseDisplay> = Vec::new();
    let lparam = LPARAM(&mut found as *mut Vec<MouseDisplay> as isize);
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(enum_proc), lparam) };
    found
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn all() -> Vec<MouseDisplay> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn d(x: f64, y: f64, w: f64, h: f64) -> MouseDisplay {
        MouseDisplay { x, y, w, h }
    }

    #[test]
    fn a_point_is_kept_from_the_corner_of_its_display() {
        let main = d(0.0, 0.0, 1920.0, 1080.0);
        let left = d(-2560.0, -200.0, 2560.0, 1440.0);
        assert_eq!(
            locate(&[main, left], -2000.0, 100.0),
            Some((left, 560.0, 300.0))
        );
        assert_eq!(locate(&[main, left], 0.0, 0.0), Some((main, 0.0, 0.0)));
        // The far edges belong to no display.
        assert_eq!(locate(&[main], 1920.0, 10.0), None);
        assert_eq!(locate(&[], 1.0, 1.0), None);
    }

    #[test]
    fn the_same_spot_after_the_displays_are_rearranged() {
        let recorded = d(-2560.0, -200.0, 2560.0, 1440.0);
        let main = d(0.0, 0.0, 1920.0, 1080.0);
        // Moved from the left of the main display to its right.
        let moved = d(1920.0, 0.0, 2560.0, 1440.0);
        assert_eq!(
            global_point(560.0, 300.0, Some(&recorded), &[main, moved]),
            Ok((2480.0, 300.0))
        );
        // Not connected, or connected at another resolution: nothing is clicked.
        for now in [
            vec![main],
            vec![main, d(1920.0, 0.0, 1920.0, 1200.0)],
            vec![],
        ] {
            let e = global_point(560.0, 300.0, Some(&recorded), &now).unwrap_err();
            assert_eq!(e, DISPLAY_MISSING);
            assert!(is_quiet(&e));
            assert!(is_quiet(&format!("アクション 2: {e}")));
        }
        assert!(!is_quiet("メニューを実行できませんでした"));
        // Off the display it is counted from: nothing is clicked on the one next to it.
        for (x, y) in [(2560.0, 10.0), (-1.0, 10.0), (10.0, 1440.0)] {
            assert!(global_point(x, y, Some(&recorded), &[main, moved]).is_err());
        }
        // A point without its display is one of the whole desktop.
        assert_eq!(global_point(5.0, 6.0, None, &[]), Ok((5.0, 6.0)));
    }

    #[test]
    fn of_two_displays_of_one_size_the_nearer_to_where_it_was() {
        let recorded = d(1920.0, 0.0, 1920.0, 1080.0);
        let a = d(0.0, 0.0, 1920.0, 1080.0);
        let b = d(1920.0, 40.0, 1920.0, 1080.0);
        assert_eq!(find(&recorded, &[a, b]), Some(b));
        assert_eq!(find(&recorded, &[b, a]), Some(b));
        assert_eq!(find(&a, &[a, b]), Some(a));
    }
}
