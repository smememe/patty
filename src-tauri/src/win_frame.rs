//! Windows: the title bar and the menu bar in the yellow of the app, like the title bar on the Mac.
//!
//! Windows 11 takes the colours of the title bar (Windows 10 ignores them and keeps its own).
//! The menu bar has no such setting, so it is drawn here, from the undocumented messages that
//! the theme library sends for it. muda draws its dark menu bar in the same way.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DRAW_TEXT_FORMAT, DT_CENTER, DT_HIDEPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, FillRect, GetWindowDC, HDC, MapWindowPoints, OffsetRect, ReleaseDC,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_HOTLIGHT, ODS_NOACCEL, ODS_SELECTED,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawMenuBar, GetClientRect, GetMenuBarInfo, GetMenuItemInfoW, GetWindowRect, HMENU,
    MENUBARINFO, MENUITEMINFOW, MIIM_STRING, OBJID_MENU, WM_NCACTIVATE, WM_NCDESTROY, WM_NCPAINT,
};
use windows::core::PWSTR;

const WM_UAHDRAWMENU: u32 = 0x0091;
const WM_UAHDRAWMENUITEM: u32 = 0x0092;
const SUBCLASS_ID: usize = 0x5041_5454;

const fn rgb(hex: u32) -> COLORREF {
    COLORREF((hex & 0xFF) << 16 | (hex & 0xFF00) | hex >> 16)
}

// The same values as in styles.css.
/// `--md-outline-variant`
const BAR: COLORREF = rgb(0xFFD97A);
/// `--fill-quiet`
const BAR_HOVER: COLORREF = rgb(0xFFEFB0);
/// `--md-on-surface`
const TEXT: COLORREF = rgb(0x3D3118);
/// `--md-outline`
const TEXT_DISABLED: COLORREF = rgb(0xB6753A);
/// `--accent`
const NAME: COLORREF = rgb(0xF2601F);

#[repr(C)]
struct UahMenu {
    hmenu: HMENU,
    hdc: HDC,
    flags: u32,
}

#[repr(C)]
struct UahMenuItem {
    position: u32,
    bar_sizes: [[u32; 2]; 2],
    popup_sizes: [[u32; 2]; 2],
    popup_metrics: [u32; 5],
}

#[repr(C)]
struct UahDrawMenuItem {
    draw: DRAWITEMSTRUCT,
    menu: UahMenu,
    item: UahMenuItem,
}

/// Call on the thread of the window, after its menu is set.
pub fn apply(hwnd: HWND) {
    for (what, color) in [(DWMWA_CAPTION_COLOR, BAR), (DWMWA_TEXT_COLOR, NAME)] {
        set_color(hwnd, what, color);
    }
    // SAFETY: `hwnd` is a live window of this thread, and the procedure removes itself with it.
    unsafe {
        if !SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, 0).as_bool() {
            eprintln!("Patty: the menu bar keeps the colour of Windows");
            return;
        }
        if let Err(e) = DrawMenuBar(hwnd) {
            eprintln!("Patty: could not redraw the menu bar: {e}");
        }
    }
}

fn set_color(hwnd: HWND, what: DWMWINDOWATTRIBUTE, color: COLORREF) {
    // SAFETY: both attributes take one COLORREF. Windows 10 does not know them and returns an error.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            what,
            (&raw const color).cast(),
            size_of::<COLORREF>() as u32,
        )
    };
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: called by Windows with the arguments of each message; `lparam` of the two menu
    // messages points at the structures above.
    unsafe {
        match msg {
            WM_UAHDRAWMENU if lparam.0 != 0 => {
                draw_bar(hwnd, &*(lparam.0 as *const UahMenu));
                LRESULT(0)
            }
            WM_UAHDRAWMENUITEM if lparam.0 != 0 => {
                draw_item(&mut *(lparam.0 as *mut UahDrawMenuItem));
                LRESULT(0)
            }
            WM_NCACTIVATE | WM_NCPAINT => {
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                cover_line_below_menu(hwnd);
                result
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(window_proc), id);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }
}

fn fill(hdc: HDC, rect: &RECT, color: COLORREF) {
    // SAFETY: the brush is made, used and deleted here.
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, rect, brush);
        let _ = DeleteObject(brush.into());
    }
}

unsafe fn draw_bar(hwnd: HWND, menu: &UahMenu) {
    let mut info = MENUBARINFO {
        cbSize: size_of::<MENUBARINFO>() as u32,
        ..Default::default()
    };
    let mut window = RECT::default();
    // SAFETY: plain queries about a live window.
    unsafe {
        if GetMenuBarInfo(hwnd, OBJID_MENU, 0, &mut info).is_err()
            || GetWindowRect(hwnd, &mut window).is_err()
        {
            return;
        }
        let mut bar = info.rcBar;
        let _ = OffsetRect(&mut bar, -window.left, -window.top);
        bar.top -= 1;
        fill(menu.hdc, &bar, BAR);
    }
}

unsafe fn draw_item(d: &mut UahDrawMenuItem) {
    let mut text = [0u16; 64];
    let mut info = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_STRING,
        dwTypeData: PWSTR(text.as_mut_ptr()),
        cch: text.len() as u32,
        ..Default::default()
    };
    let state = d.draw.itemState.0;
    let on = (ODS_HOTLIGHT.0 | ODS_SELECTED.0) & state != 0;
    let disabled = (ODS_GRAYED.0 | ODS_DISABLED.0) & state != 0;
    fill(
        d.menu.hdc,
        &d.draw.rcItem,
        if on && !disabled { BAR_HOVER } else { BAR },
    );
    // SAFETY: `info` points at `text`, which outlives the calls.
    unsafe {
        if GetMenuItemInfoW(d.menu.hmenu, d.item.position, true, &mut info).is_err() {
            return;
        }
        let mut flags: DRAW_TEXT_FORMAT = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
        if state & ODS_NOACCEL.0 != 0 {
            flags |= DT_HIDEPREFIX;
        }
        SetBkMode(d.menu.hdc, TRANSPARENT);
        SetTextColor(d.menu.hdc, if disabled { TEXT_DISABLED } else { TEXT });
        let len = (info.cch as usize).min(text.len());
        DrawTextW(d.menu.hdc, &mut text[..len], &mut d.draw.rcItem, flags);
    }
}

/// Windows draws a light line between the menu bar and the page.
unsafe fn cover_line_below_menu(hwnd: HWND) {
    let (mut client, mut window) = (RECT::default(), RECT::default());
    // SAFETY: plain queries about a live window; the device context is released here.
    unsafe {
        if GetClientRect(hwnd, &mut client).is_err() || GetWindowRect(hwnd, &mut window).is_err() {
            return;
        }
        let mut corners = [
            windows::Win32::Foundation::POINT {
                x: client.left,
                y: client.top,
            },
            windows::Win32::Foundation::POINT {
                x: client.right,
                y: client.bottom,
            },
        ];
        MapWindowPoints(Some(hwnd), None, &mut corners);
        let line = RECT {
            left: corners[0].x - window.left,
            right: corners[1].x - window.left,
            top: corners[0].y - window.top - 1,
            bottom: corners[0].y - window.top,
        };
        let hdc = GetWindowDC(Some(hwnd));
        fill(hdc, &line, BAR);
        ReleaseDC(Some(hwnd), hdc);
    }
}
