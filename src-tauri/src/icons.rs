//! Custom button icon images: normalization (<=256px PNG, Exif-oriented),
//! content-addressed storage under `<config_dir>/icons/<id>.png`, and import validation.

use crate::i18n::t;
use crate::tf;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{ImageDecoder, ImageFormat, ImageReader};

pub const ICON_IMAGE_MAX_DIM: u32 = 256;
pub const ICON_IMAGE_MAX_BYTES: usize = 512 * 1024;
/// A picked image is refused above these. The button icon, the WIP image and the display image
/// share them; the screens read the same numbers from `src/js/image-limits.js`.
pub const IMAGE_MAX_BYTES: usize = 20 * 1024 * 1024;
/// Each side, so the sentence that refuses says exactly what is checked. A round number on
/// purpose; a phone's 12-megapixel photo (4032 x 3024) fits, its 24-megapixel one does not.
pub const IMAGE_MAX_SIDE: u32 = 5000;
const APP_ICON_MAX_BYTES: usize = 10 * 1024 * 1024;
const APP_ICON_MAX_SIDE: u32 = 2000;
pub const ICON_IMPORT_MAX_COUNT: usize = 256;
pub const ICON_IMAGE_ID_LEN: usize = 32;

/// Validates an icon image ID: 32 lowercase ASCII hex characters (`^[0-9a-f]{32}$`).
pub fn is_valid_icon_image_id(id: &str) -> bool {
    id.len() == ICON_IMAGE_ID_LEN && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Pure-Rust SHA-256 (FIPS 180-4) to avoid adding an extra crate dependency.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let deltas = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(deltas[i]);
        }
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Content-addressed ID for normalized PNG bytes: first 16 bytes of SHA-256 as 32 lowercase hex chars.
pub fn icon_id_for_png(png_bytes: &[u8]) -> String {
    let hash = sha256(png_bytes);
    let mut s = String::with_capacity(ICON_IMAGE_ID_LEN);
    for b in &hash[..16] {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    let mut saw_pad = false;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            saw_pad = true;
            continue;
        }
        if saw_pad {
            return Err(t("画像データの形式が正しくありません").into());
        }
        let val: u32 = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(t("画像データの形式が正しくありません").into()),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn app_icon_too_large() -> String {
    tf!("アプリケーションのアイコンが大きすぎます (縦横{APP_ICON_MAX_SIDE}px・{}MBまで)", APP_ICON_MAX_BYTES / (1024 * 1024); APP_ICON_MAX_SIDE = APP_ICON_MAX_SIDE)
}

/// Said as a width and a height: "megapixels" tells a user nothing. The same sentence is in
/// `src/js/image-limits.js`.
pub(crate) fn image_too_large() -> String {
    tf!("画像が大きすぎます。{IMAGE_MAX_SIDE}×{IMAGE_MAX_SIDE}px・{}MBまでの画像を選択してください", IMAGE_MAX_BYTES / (1024 * 1024); IMAGE_MAX_SIDE = IMAGE_MAX_SIDE)
}

/// Whether a picture of this size may be opened, judged from its header before decoding.
fn check_image_pixels(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err(t("画像のサイズが正しくありません").into());
    }
    if width > IMAGE_MAX_SIDE || height > IMAGE_MAX_SIDE {
        return Err(image_too_large());
    }
    Ok(())
}

/// Reads an image file the user picked, refusing a heavy one before loading it into memory.
pub fn read_picked_image(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |e| tf!("画像ファイルを読み込めませんでした ({}): {e}", path.display(); e = e);
    if std::fs::metadata(path).map_err(failed)?.len() > IMAGE_MAX_BYTES as u64 {
        return Err(image_too_large());
    }
    std::fs::read(path).map_err(failed)
}

/// Checks the file size and decoder dimensions before reading any pixels.
pub(crate) fn decode_picked_image(raw: &[u8]) -> Result<image::DynamicImage, String> {
    if raw.is_empty() {
        return Err(t("画像ファイルが空です").into());
    }
    if raw.len() > IMAGE_MAX_BYTES {
        return Err(image_too_large());
    }
    let fmt = image::guess_format(raw)
        .map_err(|_| t("PNGまたはJPEGの画像を選択してください").to_string())?;
    if !matches!(fmt, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(t("PNGまたはJPEGの画像を選択してください").into());
    }
    let mut decoder = ImageReader::with_format(Cursor::new(raw), fmt)
        .into_decoder()
        .map_err(|e| tf!("画像を開けません: {e}"; e = e))?;
    let (raw_w, raw_h) = decoder.dimensions();
    check_image_pixels(raw_w, raw_h)?;
    // A broken Exif orientation is not worth refusing the picture for: it is shown as stored.
    let orientation = decoder.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(decoder)
        .map_err(|e| tf!("画像を開けません: {e}"; e = e))?;
    if let Some(orient) = orientation {
        img.apply_orientation(orient);
    }
    Ok(img)
}

/// Downscales to fit within 256x256 without upscaling and encodes as PNG.
pub fn normalize_icon_png(raw: &[u8]) -> Result<(String, Vec<u8>), String> {
    let mut img = decode_picked_image(raw)?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(t("画像のサイズが正しくありません").into());
    }
    if w > ICON_IMAGE_MAX_DIM || h > ICON_IMAGE_MAX_DIM {
        img = img.resize(ICON_IMAGE_MAX_DIM, ICON_IMAGE_MAX_DIM, FilterType::Lanczos3);
    }
    let mut png_bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|e| tf!("PNGに変換できませんでした: {e}"; e = e))?;
    if png_bytes.len() > ICON_IMAGE_MAX_BYTES {
        return Err(t("変換後の画像サイズが大きすぎます").into());
    }
    let id = icon_id_for_png(&png_bytes);
    Ok((id, png_bytes))
}

/// Crops transparent margins and soft outer drop-shadow around an app icon into a tight square
/// based on pixels with `alpha >= 128`, without upscaling. Leaves nearly-transparent or
/// already-tight images unchanged, and softly clears low-alpha shadow pixels on the outer 1px
/// edge so the shadow cut never looks like a border line.
pub fn trim_app_icon_image(img: image::DynamicImage) -> image::DynamicImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w < 4 || h < 4 {
        return img;
    }
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if rgba.get_pixel(x, y).0[3] >= 128 {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
                found = true;
            }
        }
    }
    if !found {
        return img;
    }
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    // Already fills the canvas (no meaningful margin to trim).
    if bw >= w.saturating_sub(2) && bh >= h.saturating_sub(2) {
        return img;
    }
    // Keep a 1px anti-aliasing margin inside the square, clamped to the source bounds.
    let side = bw.max(bh).saturating_add(2).min(w).min(h);
    let cx = min_x + bw / 2;
    let cy = min_y + bh / 2;
    let mut crop_x = cx.saturating_sub(side / 2);
    let mut crop_y = cy.saturating_sub(side / 2);
    if crop_x + side > w {
        crop_x = w - side;
    }
    if crop_y + side > h {
        crop_y = h - side;
    }

    let mut out = image::imageops::crop_imm(&rgba, crop_x, crop_y, side, side).to_image();
    // Soften cut drop-shadow pixels along the outer edge so they don't appear as a faint line.
    for y in 0..side {
        for x in 0..side {
            let dist = x.min(y).min(side - 1 - x).min(side - 1 - y);
            if dist <= 1 {
                let p = out.get_pixel_mut(x, y);
                if p.0[3] < 128 {
                    p.0[3] = if dist == 0 { 0 } else { p.0[3] / 2 };
                }
            }
        }
    }
    image::DynamicImage::ImageRgba8(out)
}

/// Same as `normalize_icon_png`, but trims transparent margins and outer drop-shadow first
/// (used only for icons extracted from applications, never for user-selected image files).
pub fn normalize_app_icon_png(raw: &[u8]) -> Result<(String, Vec<u8>), String> {
    if raw.is_empty() {
        return Err(t("画像ファイルが空です").into());
    }
    if raw.len() > APP_ICON_MAX_BYTES {
        return Err(app_icon_too_large());
    }
    let fmt = image::guess_format(raw)
        .map_err(|_| t("PNGまたはJPEGの画像を選択してください").to_string())?;
    if !matches!(fmt, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(t("PNGまたはJPEGの画像を選択してください").into());
    }
    let mut decoder = ImageReader::with_format(Cursor::new(raw), fmt)
        .into_decoder()
        .map_err(|e| tf!("画像を開けません: {e}"; e = e))?;
    let (raw_w, raw_h) = decoder.dimensions();
    if raw_w == 0 || raw_h == 0 {
        return Err(t("画像のサイズが正しくありません").into());
    }
    if raw_w > APP_ICON_MAX_SIDE || raw_h > APP_ICON_MAX_SIDE {
        return Err(app_icon_too_large());
    }
    let orientation = decoder.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(decoder)
        .map_err(|e| tf!("画像を開けません: {e}"; e = e))?;
    if let Some(orient) = orientation {
        img.apply_orientation(orient);
    }
    img = trim_app_icon_image(img);
    let (w, h) = (img.width(), img.height());
    if w > ICON_IMAGE_MAX_DIM || h > ICON_IMAGE_MAX_DIM {
        img = img.resize(ICON_IMAGE_MAX_DIM, ICON_IMAGE_MAX_DIM, FilterType::Lanczos3);
    }
    let mut png_bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|e| tf!("PNGに変換できませんでした: {e}"; e = e))?;
    if png_bytes.len() > ICON_IMAGE_MAX_BYTES {
        return Err(t("変換後の画像サイズが大きすぎます").into());
    }
    let id = icon_id_for_png(&png_bytes);
    Ok((id, png_bytes))
}

/// Validates a bundled base64 PNG during config import.
pub fn validate_imported_icon_png(id: &str, b64: &str) -> Result<Vec<u8>, String> {
    if !is_valid_icon_image_id(id) {
        return Err(tf!("画像IDが正しくありません ({id})"; id = id));
    }
    let bytes = base64_decode(b64)?;
    if bytes.is_empty() || bytes.len() > ICON_IMAGE_MAX_BYTES {
        return Err(tf!("画像の容量が上限を超えています ({id})"; id = id));
    }
    let decoder = ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Png)
        .into_decoder()
        .map_err(|_| tf!("PNG画像として読み込めませんでした ({id})"; id = id))?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > ICON_IMAGE_MAX_DIM || h > ICON_IMAGE_MAX_DIM {
        return Err(
            tf!("画像の大きさが上限 (256px) を超えています ({id}: {w}x{h})"; id = id, w = w, h = h),
        );
    }
    image::DynamicImage::from_decoder(decoder)
        .map_err(|_| tf!("PNG画像として読み込めませんでした ({id})"; id = id))?;
    let actual_id = icon_id_for_png(&bytes);
    if actual_id != id {
        return Err(tf!("画像データとIDが一致しません ({id})"; id = id));
    }
    Ok(bytes)
}

/// Returns the `icons/` directory next to `config.json`.
pub fn icons_dir_for_config(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("icons")
}

/// Atomically stores `<id>.png` inside `dir` (temp file + rename). No-op if already present.
pub fn save_icon_png(dir: &Path, id: &str, png_bytes: &[u8]) -> Result<PathBuf, String> {
    if !is_valid_icon_image_id(id) {
        return Err(tf!("画像IDが正しくありません ({id})"; id = id));
    }
    let dest = dir.join(format!("{id}.png"));
    if dest.exists() {
        return Ok(dest);
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| tf!("画像フォルダを作成できませんでした ({}): {e}", dir.display(); e = e))?;
    let tmp = dir.join(format!(".{id}.png.tmp.{}", std::process::id()));
    std::fs::write(&tmp, png_bytes)
        .map_err(|e| tf!("画像を書き込めませんでした ({}): {e}", tmp.display(); e = e))?;
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        if dest.exists() {
            return Ok(dest);
        }
        return Err(tf!("画像を保存できませんでした ({}): {e}", dest.display(); e = e));
    }
    Ok(dest)
}

/// Loads `<id>.png` as a `data:image/png;base64,...` URL, or `None` if missing or invalid.
pub fn load_icon_data_url(dir: &Path, id: &str) -> Option<String> {
    if !is_valid_icon_image_id(id) {
        return None;
    }
    let path = dir.join(format!("{id}.png"));
    let bytes = std::fs::read(&path).ok()?;
    if bytes.is_empty() || bytes.len() > ICON_IMAGE_MAX_BYTES {
        return None;
    }
    Some(format!("data:image/png;base64,{}", base64_encode(&bytes)))
}

/// Reads referenced icon files for export. Missing files are skipped and reported in `missing`.
pub fn collect_export_icons<'a>(
    dir: &Path,
    ids: impl IntoIterator<Item = &'a str>,
) -> (BTreeMap<String, String>, Vec<String>) {
    let mut found = BTreeMap::new();
    let mut missing = Vec::new();
    for id in ids {
        if found.contains_key(id) || missing.iter().any(|m| m == id) {
            continue;
        }
        if !is_valid_icon_image_id(id) {
            continue;
        }
        let path = dir.join(format!("{id}.png"));
        match std::fs::read(&path) {
            Ok(bytes) if !bytes.is_empty() && bytes.len() <= ICON_IMAGE_MAX_BYTES => {
                found.insert(id.to_string(), base64_encode(&bytes));
            }
            _ => {
                missing.push(id.to_string());
            }
        }
    }
    (found, missing)
}

/// Validates all bundled icon images before writing any of them, then saves them into `dir`.
pub fn import_bundled_icons(dir: &Path, bundled: &BTreeMap<String, String>) -> Result<(), String> {
    if bundled.len() > ICON_IMPORT_MAX_COUNT {
        return Err(
            tf!("含まれる画像が多すぎます (上限{ICON_IMPORT_MAX_COUNT}枚)"; ICON_IMPORT_MAX_COUNT = ICON_IMPORT_MAX_COUNT),
        );
    }
    let mut validated: Vec<(&str, Vec<u8>)> = Vec::with_capacity(bundled.len());
    for (id, b64) in bundled {
        let bytes = validate_imported_icon_png(id, b64)?;
        validated.push((id.as_str(), bytes));
    }
    for (id, bytes) in validated {
        save_icon_png(dir, id, &bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn make_png(w: u32, h: u32, pixel: [u8; 4]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, Rgba(pixel));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn sha256_matches_standard_test_vectors() {
        let hex =
            |bytes: [u8; 32]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn normalize_downscales_over_256_and_keeps_smaller_images() {
        let big = make_png(512, 256, [255, 0, 0, 128]);
        let (id_big, png_big) = normalize_icon_png(&big).unwrap();
        assert!(is_valid_icon_image_id(&id_big));
        let dec = image::load_from_memory_with_format(&png_big, ImageFormat::Png).unwrap();
        assert_eq!((dec.width(), dec.height()), (256, 128));
        assert_eq!(dec.to_rgba8().get_pixel(0, 0).0[3], 128);

        let small = make_png(64, 48, [0, 200, 100, 255]);
        let (id_small, png_small) = normalize_icon_png(&small).unwrap();
        let dec_s = image::load_from_memory_with_format(&png_small, ImageFormat::Png).unwrap();
        assert_eq!((dec_s.width(), dec_s.height()), (64, 48));
        assert_ne!(id_big, id_small);
    }

    #[test]
    fn normalize_applies_jpeg_exif_orientation() {
        // Encode a 40x20 JPEG and inject a minimal APP1 Exif Orientation = 6 (90 deg CW).
        let img = image::RgbImage::from_pixel(40, 20, image::Rgb([10, 20, 30]));
        let mut jpg = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(&jpg[0..2], &[0xff, 0xd8]);
        // Little-endian TIFF with 1 IFD entry: tag 0x0112 (Orientation), type SHORT (3), count 1, value 6.
        let tiff: [u8; 26] = [
            b'I', b'I', 0x2a, 0x00, 0x08, 0x00, 0x00, 0x00, // TIFF header
            0x01, 0x00, // 1 entry
            0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00,
            0x00, // Orient=6
            0x00, 0x00, 0x00, 0x00, // next IFD
        ];
        let mut app1 = Vec::new();
        app1.extend_from_slice(&[0xff, 0xe1]);
        let seg_len = (2 + 6 + tiff.len()) as u16;
        app1.extend_from_slice(&seg_len.to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        let mut with_exif = Vec::new();
        with_exif.extend_from_slice(&jpg[0..2]);
        with_exif.extend_from_slice(&app1);
        with_exif.extend_from_slice(&jpg[2..]);

        let (_, png) = normalize_icon_png(&with_exif).unwrap();
        let dec = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap();
        assert_eq!((dec.width(), dec.height()), (20, 40));
    }

    #[test]
    fn validate_imported_rejects_bad_id_corrupt_oversize_and_mismatch() {
        let valid_png = make_png(32, 32, [1, 2, 3, 255]);
        let valid_id = icon_id_for_png(&valid_png);
        let valid_b64 = base64_encode(&valid_png);
        assert!(validate_imported_icon_png(&valid_id, &valid_b64).is_ok());

        // Bad ID (path traversal / uppercase / wrong length)
        assert!(validate_imported_icon_png("../etc/passwd", &valid_b64).is_err());
        assert!(validate_imported_icon_png(&valid_id.to_uppercase(), &valid_b64).is_err());

        // Corrupt PNG bytes
        let corrupt = b"not a png";
        assert!(
            validate_imported_icon_png(&icon_id_for_png(corrupt), &base64_encode(corrupt)).is_err()
        );

        // Oversized dimensions (300x300)
        let big = make_png(300, 300, [10, 20, 30, 255]);
        assert!(validate_imported_icon_png(&icon_id_for_png(&big), &base64_encode(&big)).is_err());

        // Hash mismatch
        let wrong_id = "0".repeat(32);
        assert!(validate_imported_icon_png(&wrong_id, &valid_b64).is_err());
    }

    /// A PNG with a header and an empty IDAT: enough to read the size, not to decode the pixels.
    fn png_header_only(width: u32, height: u32) -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            let mut body = Vec::from(&kind[..]);
            body.extend_from_slice(data);
            let mut crc: u32 = 0xffff_ffff;
            for &b in &body {
                crc ^= b as u32;
                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        (crc >> 1) ^ 0xedb8_8320
                    } else {
                        crc >> 1
                    };
                }
            }
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(&(!crc).to_be_bytes());
        }
        let mut fake = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut fake, b"IHDR", &ihdr);
        chunk(&mut fake, b"IDAT", &[]);
        chunk(&mut fake, b"IEND", &[]);
        fake
    }

    #[test]
    fn picked_images_are_limited_to_20mb_and_5000px_a_side() {
        assert_eq!(IMAGE_MAX_BYTES, 20 * 1024 * 1024);
        assert_eq!(IMAGE_MAX_SIDE, 5000);
        assert!(check_image_pixels(5000, 5000).is_ok());
        assert!(check_image_pixels(4032, 3024).is_ok());
        assert!(check_image_pixels(5712, 4284).is_err());
        assert!(
            check_image_pixels(5001, 100)
                .unwrap_err()
                .contains("5000×5000px")
        );
        assert!(check_image_pixels(1, 5001).is_err());
        assert!(check_image_pixels(0, 10).is_err());
        assert!(check_image_pixels(u32::MAX, u32::MAX).is_err());

        let small = {
            let mut out = Vec::new();
            image::DynamicImage::new_rgba8(300, 10)
                .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
                .unwrap();
            out
        };
        assert!(normalize_icon_png(&small).is_ok());
        // Decided from the header alone: at the limit it goes on to decoding (and fails there,
        // for want of pixel data); one pixel more on a side is refused before that.
        let at_limit = normalize_icon_png(&png_header_only(5000, 5000)).unwrap_err();
        assert!(!at_limit.contains("大きすぎ"), "{at_limit}");
        for over in [png_header_only(5000, 5001), png_header_only(5001, 5000)] {
            let msg = normalize_icon_png(&over).unwrap_err();
            assert_eq!(
                msg,
                "画像が大きすぎます。5000×5000px・20MBまでの画像を選択してください"
            );
            assert!(
                normalize_app_icon_png(&over)
                    .unwrap_err()
                    .contains("2000px")
            );
        }

        let path = std::env::temp_dir().join(format!("patty-heavy-{}.png", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(IMAGE_MAX_BYTES as u64).unwrap();
        let at_limit = read_picked_image(&path);
        file.set_len(IMAGE_MAX_BYTES as u64 + 1).unwrap();
        let over = read_picked_image(&path);
        let _ = std::fs::remove_file(&path);
        assert!(at_limit.is_ok());
        assert!(over.unwrap_err().contains("20MB"));
        assert!(
            normalize_icon_png(&vec![0; IMAGE_MAX_BYTES + 1])
                .unwrap_err()
                .contains("20MB")
        );
    }

    #[test]
    fn extracted_icons_keep_their_own_input_limits() {
        let at_limit = make_png(2000, 1, [0, 0, 0, 255]);
        assert!(normalize_app_icon_png(&at_limit).is_ok());
        for (w, h) in [(2001, 1), (1, 2001)] {
            let header = png_header_only(w, h);
            assert_eq!(
                normalize_app_icon_png(&header).unwrap_err(),
                app_icon_too_large()
            );
            assert!(
                !normalize_icon_png(&header)
                    .unwrap_err()
                    .contains("大きすぎ")
            );
        }
        let mut raw = at_limit;
        raw.resize(10 * 1024 * 1024, 0);
        assert!(normalize_app_icon_png(&raw).is_ok());
        raw.push(0);
        assert_eq!(
            normalize_app_icon_png(&raw).unwrap_err(),
            app_icon_too_large()
        );
        assert!(normalize_icon_png(&raw).is_ok());
    }

    #[test]
    fn rejects_huge_png_dimensions_before_decoding() {
        // A header declaring 14000x14000 without pixel data: must reject on IHDR alone.
        let fake = png_header_only(14_000, 14_000);
        assert!(normalize_icon_png(&fake).unwrap_err().contains("大きすぎ"));
        assert!(
            validate_imported_icon_png(&icon_id_for_png(&fake), &base64_encode(&fake)).is_err()
        );
    }

    #[test]
    fn trim_app_icon_crops_margins_softens_shadow_and_keeps_tight_or_empty_images() {
        // 1. 256x256 with 28px transparent margin + faint shadow (alpha 40) around a 200x200 opaque icon.
        let mut padded = RgbaImage::from_pixel(256, 256, Rgba([0, 0, 0, 0]));
        for y in 24..232 {
            for x in 24..232 {
                padded.put_pixel(x, y, Rgba([0, 0, 0, 40]));
            }
        }
        for y in 28..228 {
            for x in 28..228 {
                padded.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mut raw = Vec::new();
        image::DynamicImage::ImageRgba8(padded)
            .write_to(&mut Cursor::new(&mut raw), ImageFormat::Png)
            .unwrap();
        let (_, trimmed_png) = normalize_app_icon_png(&raw).unwrap();
        let dec = image::load_from_memory_with_format(&trimmed_png, ImageFormat::Png).unwrap();
        assert_eq!(dec.width(), dec.height());
        assert_eq!(dec.width(), 202); // 200 + 2px anti-aliasing border, no upscaling
        // Outer edge shadow pixels (<128 alpha) are cleared to 0 so no faint cut line appears.
        assert_eq!(dec.to_rgba8().get_pixel(0, 100).0[3], 0);
        assert_eq!(dec.to_rgba8().get_pixel(100, 100).0[3], 255);

        // 2. Already-tight 128x128 opaque image stays 128x128.
        let tight = make_png(128, 128, [30, 60, 90, 255]);
        let (_, tight_png) = normalize_app_icon_png(&tight).unwrap();
        let dec_t = image::load_from_memory_with_format(&tight_png, ImageFormat::Png).unwrap();
        assert_eq!((dec_t.width(), dec_t.height()), (128, 128));

        // 3. Nearly transparent image (all pixels alpha < 128) is not cropped.
        let faint = make_png(100, 100, [255, 255, 255, 50]);
        let (_, faint_png) = normalize_app_icon_png(&faint).unwrap();
        let dec_f = image::load_from_memory_with_format(&faint_png, ImageFormat::Png).unwrap();
        assert_eq!((dec_f.width(), dec_f.height()), (100, 100));
    }
}
