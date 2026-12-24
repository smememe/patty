//! The orange dot on the tray icon while a newer version is out.

/// Same orange as `--accent` in styles.css. Green already means "connected" in the window.
const ORANGE: (u8, u8, u8) = (0xF2, 0x60, 0x1F);

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::NSObjectProtocol;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{NSAutoresizingMaskOptions, NSBezierPath, NSColor, NSView};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    const SIZE: f64 = 7.0;

    define_class!(
        #[unsafe(super(NSView))]
        #[thread_kind = MainThreadOnly]
        struct Dot;

        unsafe impl NSObjectProtocol for Dot {}

        impl Dot {
            #[unsafe(method(drawRect:))]
            fn draw_rect(&self, _dirty: NSRect) {
                let (r, g, b) = super::ORANGE;
                let f = |v: u8| f64::from(v) / 255.0;
                NSColor::colorWithSRGBRed_green_blue_alpha(f(r), f(g), f(b), 1.0).set();
                NSBezierPath::bezierPathWithOvalInRect(self.bounds()).fill();
            }
        }
    );

    /// A view over the icon: a template image has no colors of its own, and has to stay one to follow
    /// light and dark menu bars.
    pub fn show(tray: &tauri::tray::TrayIcon, on: bool) -> tauri::Result<()> {
        tray.with_inner_tray_icon(move |inner| {
            let (Some(mtm), Some(item)) = (MainThreadMarker::new(), inner.ns_status_item()) else {
                return;
            };
            let button: Option<Retained<NSView>> = unsafe { msg_send![&*item, button] };
            let Some(button) = button else { return };
            for view in button.subviews() {
                if view.downcast_ref::<Dot>().is_some() {
                    view.removeFromSuperview();
                }
            }
            if !on {
                return;
            }
            let size = button.bounds().size;
            let top = size.height / 2.0 - 9.5;
            let at = NSPoint::new(
                size.width / 2.0 + 3.5,
                if button.isFlipped() {
                    top
                } else {
                    size.height - top - SIZE
                },
            );
            let rect = NSRect::new(at, NSSize::new(SIZE, SIZE));
            let dot: Retained<Dot> =
                unsafe { msg_send![super(Dot::alloc(mtm).set_ivars(())), initWithFrame: rect] };
            dot.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewMinXMargin
                    | NSAutoresizingMaskOptions::ViewMaxXMargin
                    | NSAutoresizingMaskOptions::ViewMinYMargin
                    | NSAutoresizingMaskOptions::ViewMaxYMargin,
            );
            // Under the view that takes the clicks, so the whole icon still opens the menu.
            button.addSubview_positioned_relativeTo(
                &dot,
                objc2_app_kit::NSWindowOrderingMode::Below,
                None,
            );
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {

    pub fn show(tray: &tauri::tray::TrayIcon, on: bool) -> tauri::Result<()> {
        let Some(icon) = tray.app_handle().default_window_icon() else {
            return Ok(());
        };
        let (w, h) = (icon.width(), icon.height());
        let mut rgba = icon.rgba().to_vec();
        if on {
            super::draw_dot(&mut rgba, w, h);
        }
        tray.set_icon(Some(tauri::image::Image::new_owned(rgba, w, h)))
    }
}

pub use imp::show;

/// Draws the dot into the top right corner of an RGBA picture.
#[cfg(any(not(target_os = "macos"), test))]
fn draw_dot(rgba: &mut [u8], w: u32, h: u32) {
    let r = f64::from(w.min(h)) * 0.22;
    let (cx, cy) = (f64::from(w) - r, r);
    let (cr, cg, cb) = ORANGE;
    for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        let d = (f64::from(x) + 0.5 - cx).hypot(f64::from(y) + 0.5 - cy);
        let cover = (r + 0.5 - d).clamp(0.0, 1.0);
        if cover == 0.0 {
            continue;
        }
        let under = f64::from(px[3]) / 255.0 * (1.0 - cover);
        let alpha = cover + under;
        for (c, v) in px.iter_mut().zip([cr, cg, cb]) {
            *c = ((f64::from(v) * cover + f64::from(*c) * under) / alpha).round() as u8;
        }
        px[3] = (alpha * 255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_dot_sits_in_the_top_right_corner() {
        let (w, h) = (32u32, 32u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        super::draw_dot(&mut rgba, w, h);
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        assert_eq!(at(25, 7), [0xF2, 0x60, 0x1F, 255]);
        assert_eq!(at(5, 5)[3], 0);
        assert_eq!(at(25, 25)[3], 0);
        assert_eq!(at(31, 0)[3], 0);
    }
}
