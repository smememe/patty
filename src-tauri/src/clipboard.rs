//! Puts the finished WIP image on the clipboard. Nothing else in Patty writes there.

#[cfg(not(target_os = "windows"))]
use crate::i18n::t;
#[cfg(any(target_os = "windows", test))]
use crate::tf;
use tauri::WebviewWindow;

#[cfg(target_os = "macos")]
pub(crate) fn write_png(_window: &WebviewWindow, png: &[u8]) -> Result<(), String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
    use objc2_foundation::NSData;

    let data = NSData::with_bytes(png);
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: the constant is a string AppKit provides for the life of the process.
    if board.setData_forType(Some(&data), unsafe { NSPasteboardTypePNG }) {
        Ok(())
    } else {
        Err(t("クリップボードに書き込めませんでした").into())
    }
}

/// As "PNG", which browsers take first, and as a bitmap for the apps that know only that.
#[cfg(target_os = "windows")]
pub(crate) fn write_png(window: &WebviewWindow, png: &[u8]) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::CF_DIB;
    use windows::core::w;

    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: made only after OpenClipboard succeeded on this thread.
            let _ = unsafe { CloseClipboard() };
        }
    }

    fn put(format: u32, bytes: &[u8]) -> windows::core::Result<()> {
        // SAFETY: the block is as long as what is copied into it. The clipboard owns it once
        // SetClipboardData succeeds; until then it is freed here.
        unsafe {
            let block: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let target = GlobalLock(block);
            if target.is_null() {
                let error = windows::core::Error::from_win32();
                let _ = GlobalFree(Some(block));
                return Err(error);
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(block);
            if let Err(error) = SetClipboardData(format, Some(HANDLE(block.0))) {
                let _ = GlobalFree(Some(block));
                return Err(error);
            }
        }
        Ok(())
    }

    let failed = |e: windows::core::Error| tf!("クリップボードに書き込めませんでした: {e}"; e = e);
    // Made before the clipboard is opened, so other apps are kept out only briefly.
    let bitmap = dib(png)?;
    let owner = window
        .hwnd()
        .map_err(|e| tf!("ウィンドウを取得できませんでした: {e}"; e = e))?;
    // Tauri has a `windows` crate of another version.
    let owner = HWND(owner.0);
    // Another app may be reading it just now.
    let mut tries = 0;
    let _open = loop {
        // SAFETY: the window belongs to this process.
        match unsafe { OpenClipboard(Some(owner)) } {
            Ok(()) => break Open,
            Err(e) if tries == 10 => return Err(failed(e)),
            Err(_) => tries += 1,
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    // SAFETY: the clipboard is open on this thread.
    unsafe { EmptyClipboard() }.map_err(failed)?;
    // SAFETY: a constant string.
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    if png_format != 0 {
        put(png_format, png).map_err(failed)?;
    }
    put(u32::from(CF_DIB.0), &bitmap).map_err(failed)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn write_png(_window: &WebviewWindow, _png: &[u8]) -> Result<(), String> {
    Err(t("このOSではコピーできません").into())
}

/// The picture as a device-independent bitmap: a BITMAPINFOHEADER, then rows of BGR from the bottom up,
/// each filled up to four bytes.
#[cfg(any(target_os = "windows", test))]
fn dib(png: &[u8]) -> Result<Vec<u8>, String> {
    const HEADER: u32 = 40;
    let picture = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| tf!("画像を開けません: {e}"; e = e))?
        .into_rgb8();
    let (width, height) = picture.dimensions();
    let row = (width as usize * 3).next_multiple_of(4);
    let size = row * height as usize;
    let mut out = Vec::with_capacity(HEADER as usize + size);
    out.extend(HEADER.to_le_bytes());
    out.extend(width.to_le_bytes());
    out.extend(height.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // planes
    out.extend(24u16.to_le_bytes()); // bits per pixel
    out.extend(0u32.to_le_bytes()); // BI_RGB
    out.extend((size as u32).to_le_bytes());
    out.extend([0; 16]); // resolution and palette
    for line in picture.as_raw().chunks_exact(width as usize * 3).rev() {
        let start = out.len();
        for pixel in line.as_chunks::<3>().0 {
            out.extend([pixel[2], pixel[1], pixel[0]]);
        }
        out.resize(start + row, 0);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitmap_is_blue_first_from_the_bottom_up_with_filled_rows() {
        let picture = image::RgbImage::from_raw(1, 2, vec![1, 2, 3, /* below */ 4, 5, 6]).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let bitmap = dib(png.get_ref()).unwrap();
        assert_eq!(bitmap.len(), 40 + 8);
        assert_eq!(bitmap[..4], [40, 0, 0, 0]);
        assert_eq!(bitmap[4..12], [1, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(bitmap[20..24], [8, 0, 0, 0]);
        assert_eq!(bitmap[40..], [6, 5, 4, 0, 3, 2, 1, 0]);
        assert!(dib(b"not a picture").is_err());
    }
}
