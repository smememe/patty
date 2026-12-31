use crate::i18n::t;
use crate::tf;
use std::fs::{self, OpenOptions};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use image::{ImageFormat, ImageReader};
use tauri::http::{Method, Request, Response, StatusCode, header};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder, WebviewWindow, Wry};
use tauri_plugin_dialog::DialogExt;

const MAX_BYTES: usize = 50 * 1024 * 1024;
const MAX_PIXELS: u64 = 16_000_000;
/// The page copies the size it writes as a JPEG, at most 1000 x 1000.
const MAX_COPY_PIXELS: usize = 1_000_000;
static SAVING: AtomicBool = AtomicBool::new(false);
const SAVE_DIRECTORY: &str = "wip-save-directory.json";
/// What the page left when its window was closed: a picture that was not saved, and how it was shown.
/// Only the page reads it. It is never written to disk, so it ends with the app.
static KEPT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveFormat {
    Png,
    Jpeg,
    Psd,
}

impl SaveFormat {
    fn from_content_type(content_type: &str) -> Option<Self> {
        match content_type {
            "image/png" => Some(Self::Png),
            "image/jpeg" => Some(Self::Jpeg),
            "image/vnd.adobe.photoshop" => Some(Self::Psd),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Psd => "PSD",
        }
    }

    /// The first one is used for new files.
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Png => &["png"],
            Self::Jpeg => &["jpg", "jpeg"],
            Self::Psd => &["psd"],
        }
    }
}

/// Width and height of a PSD file like the page writes, or `None` when it is something else or cut short.
fn psd_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| {
        let four = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_be_bytes(four.try_into().ok()?))
    };
    // Version 1, six empty bytes, three channels; 8 bits, RGB.
    if !bytes.starts_with(b"8BPS\0\x01\0\0\0\0\0\0\0\x03") || bytes.get(22..26)? != [0, 8, 0, 3] {
        return None;
    }
    let (height, width) = (number(14)?, number(18)?);
    // The palette, the resources and the layers, each after its length.
    let mut at = 26_usize;
    for _ in 0..3 {
        at = at.checked_add(4)?.checked_add(number(at)? as usize)?;
    }
    // The whole image: packed, the length of every row of the three channels, then the rows.
    let image = bytes.get(at..)?;
    let rows = (height as usize).checked_mul(6)?;
    let lengths = image.strip_prefix(&[0, 1])?.get(..rows)?;
    let packed: usize = lengths
        .as_chunks::<2>()
        .0
        .iter()
        .map(|n| usize::from(u16::from_be_bytes(*n)))
        .sum();
    (image.len() == 2 + rows + packed).then_some((width, height))
}

fn validate_image(content_type: &str, bytes: &[u8]) -> Result<SaveFormat, String> {
    let format = SaveFormat::from_content_type(content_type)
        .ok_or(t("PNG・JPEG・PSDのどれかを指定してください"))?;
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(t("画像データが空か、50MiBを超えています").into());
    }
    let mismatch = t("画像データと指定された形式が一致しません");
    let checked = |wanted: ImageFormat| {
        if image::guess_format(bytes).ok() != Some(wanted) {
            return Err(mismatch.to_string());
        }
        ImageReader::with_format(Cursor::new(bytes), wanted)
            .into_dimensions()
            .map_err(|e| tf!("画像の大きさを取得できませんでした: {e}"; e = e))
    };
    let (width, height) = match format {
        SaveFormat::Png => checked(ImageFormat::Png)?,
        SaveFormat::Jpeg => checked(ImageFormat::Jpeg)?,
        SaveFormat::Psd => psd_dimensions(bytes).ok_or(mismatch)?,
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(t("画像の大きさが範囲外です (上限1600万画素)").into());
    }
    Ok(format)
}

fn extension_matches(path: &Path, format: SaveFormat) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            format
                .extensions()
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

fn suggested_name(name: &str, format: SaveFormat) -> String {
    let path = Path::new(name);
    let stem = if extension_matches(path, format) {
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("wip")
    } else {
        name
    };
    let stem: String = stem
        .chars()
        .take(60)
        .map(|ch| {
            if ch.is_control() || "\\/:*?\"<>|".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let stem = stem.trim_matches([' ', '.']);
    let stem = if stem.is_empty() { "wip" } else { stem };
    format!("{stem}.{}", format.extensions()[0])
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other(t("保存先フォルダがありません")))?;
    let (temp, mut file) = loop {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(".patty-wip-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| crate::replace_file(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn last_directory(state: &Path) -> Option<PathBuf> {
    match fs::read(state) {
        Ok(bytes) => match serde_json::from_slice::<PathBuf>(&bytes) {
            Ok(path) => Some(path).filter(|p| p.is_absolute() && p.is_dir()),
            Err(e) => {
                eprintln!("Patty: WIP の前回保存先を読めませんでした: {e}");
                None
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => {
            eprintln!("Patty: WIP の前回保存先を読めませんでした: {e}");
            None
        }
    }
}

/// Whether the save dialog is open or the file is being written.
pub(crate) fn is_saving() -> bool {
    SAVING.load(Ordering::Acquire)
}

/// False when the dialog was closed without choosing a file.
fn save(
    window: &WebviewWindow,
    content_type: &str,
    name: &str,
    bytes: &[u8],
) -> Result<bool, String> {
    struct SaveGuard;
    impl Drop for SaveGuard {
        fn drop(&mut self) {
            SAVING.store(false, Ordering::Release);
        }
    }
    if SAVING.swap(true, Ordering::Acquire) {
        return Err(t("前回の書き出しを実行中です").into());
    }
    let _guard = SaveGuard;
    if crate::quit::is_installing() {
        return Err(t("アップデート中は書き出せません").into());
    }
    let format = validate_image(content_type, bytes)?;
    // Only remembers the folder for next time: the picture is saved without it too.
    let state_dir = window
        .path()
        .app_local_data_dir()
        .inspect_err(|e| eprintln!("Patty: WIP の保存先の記録場所を取得できませんでした: {e}"))
        .ok();
    let mut directory = state_dir
        .as_ref()
        .and_then(|dir| last_directory(&dir.join(SAVE_DIRECTORY)));
    let mut filename = suggested_name(name, format);
    let mut title = t("WIP画像を書き出す").to_string();
    let path = loop {
        let mut dialog = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title(&title)
            .add_filter(format.label(), format.extensions());
        // On macOS rfd joins the suggested name to the directory, so only one of the two can be given.
        // The save panel itself opens in the folder used last there.
        if !cfg!(target_os = "macos")
            && let Some(dir) = &directory
        {
            dialog = dialog.set_directory(dir);
        }
        dialog = dialog.set_file_name(&filename);
        let Some(picked) = dialog.blocking_save_file() else {
            return Ok(false);
        };
        let path = picked
            .into_path()
            .map_err(|e| tf!("保存先を取得できませんでした: {e}"; e = e))?;
        if extension_matches(&path, format) {
            break path;
        }
        // The dialog must confirm the final path, including any extension it adds.
        directory = path.parent().map(Path::to_path_buf);
        filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        filename = suggested_name(&filename, format);
        title = tf!("WIP画像を書き出す (.{})", format.extensions()[0]);
    };

    let parent = path
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or(t("保存先フォルダを取得できませんでした"))?;
    write_atomic(&path, bytes).map_err(|e| tf!("書き込めませんでした: {e}"; e = e))?;
    if let Some(Err(e)) = state_dir.map(|dir| remember_directory(&dir, parent)) {
        eprintln!("Patty: WIP の保存先フォルダを記録できませんでした: {e}");
    }
    Ok(true)
}

/// Puts a PNG on the clipboard, for pasting into a post.
fn copy(window: &WebviewWindow, content_type: &str, bytes: &[u8]) -> Result<(), String> {
    if validate_image(content_type, bytes)? != SaveFormat::Png {
        return Err(t("コピーできるのはPNGだけです").into());
    }
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png)
        .into_dimensions()
        .map_err(|e| tf!("画像の大きさを取得できませんでした: {e}"; e = e))?;
    if width as usize * height as usize > MAX_COPY_PIXELS {
        return Err(t("コピーするには画像が大きすぎます").into());
    }
    crate::clipboard::write_png(window, bytes)
}

fn remember_directory(state_dir: &Path, saved: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(state_dir)?;
    write_atomic(&state_dir.join(SAVE_DIRECTORY), &serde_json::to_vec(saved)?)?;
    Ok(())
}

/// Holds what the page left, in place of what was there. Empty when nothing is to come back.
fn keep(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_BYTES {
        return Err(t("画像データが50MiBを超えています").into());
    }
    *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = bytes.to_vec();
    Ok(())
}

/// Whether a picture that was not saved would end with the app.
#[tauri::command]
pub(crate) fn wip_picture_kept() -> bool {
    !KEPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
}

/// It stays until the page leaves something else: the window can be closed before the picture is shown.
fn kept() -> Vec<u8> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn respond(responder: UriSchemeResponder, status: StatusCode, message: String) {
    respond_with(
        responder,
        status,
        "text/plain; charset=utf-8",
        message.into_bytes(),
    );
}

fn respond_with(
    responder: UriSchemeResponder,
    status: StatusCode,
    content_type: &str,
    body: Vec<u8>,
) {
    let response = Response::builder()
        .status(status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_ALLOW_METHODS, "POST")
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type")
        .header(header::CONTENT_TYPE, content_type)
        .body(body)
        .expect("valid WIP save response");
    responder.respond(response);
}

pub(crate) fn handle_request(
    ctx: UriSchemeContext<'_, Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let window = (ctx.webview_label() == crate::WIP_WINDOW)
        .then(|| ctx.app_handle().get_webview_window(crate::WIP_WINDOW))
        .flatten();
    let Some(window) = window else {
        respond(
            responder,
            StatusCode::FORBIDDEN,
            t("WIP画像からのみ書き出せます").into(),
        );
        return;
    };
    if request.method() == Method::OPTIONS {
        respond(responder, StatusCode::NO_CONTENT, String::new());
        return;
    }
    let path = request.uri().path().to_string();
    if request.method() != Method::POST
        || !matches!(path.as_str(), "/copy" | "/save" | "/keep" | "/kept")
    {
        respond(
            responder,
            StatusCode::BAD_REQUEST,
            t("保存要求が正しくありません").into(),
        );
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let local = window.url().is_ok_and(|url| {
            matches!(
                (url.scheme(), url.host_str()),
                ("tauri", Some("localhost")) | ("http", Some("tauri.localhost"))
            ) && url.path() == "/wip.html"
        });
        if !local {
            respond(
                responder,
                StatusCode::FORBIDDEN,
                t("WIP画像からのみ書き出せます").into(),
            );
            return;
        }
        if path == "/keep" {
            match keep(request.body()) {
                Ok(()) => respond(responder, StatusCode::NO_CONTENT, String::new()),
                Err(message) => respond(responder, StatusCode::BAD_REQUEST, message),
            }
            return;
        }
        if path == "/kept" {
            respond_with(
                responder,
                StatusCode::OK,
                "application/octet-stream",
                kept(),
            );
            return;
        }
        let content_type = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        if path == "/copy" {
            match copy(&window, content_type, request.body()) {
                Ok(()) => respond(responder, StatusCode::NO_CONTENT, String::new()),
                Err(message) => respond(responder, StatusCode::BAD_REQUEST, message),
            }
            return;
        }
        let name = tauri::Url::parse(&request.uri().to_string())
            .ok()
            .and_then(|url| {
                url.query_pairs()
                    .find(|(key, _)| key == "name")
                    .map(|(_, value)| value.into_owned())
            });
        match save(
            &window,
            content_type,
            name.as_deref().unwrap_or("wip"),
            request.body(),
        ) {
            Ok(true) => respond(responder, StatusCode::NO_CONTENT, String::new()),
            // Not saved: the page still has to keep it when it is closed.
            Ok(false) => respond(responder, StatusCode::ACCEPTED, String::new()),
            Err(message) => respond(responder, StatusCode::BAD_REQUEST, message),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psd_has_to_be_whole() {
        let mut psd = b"8BPS\0\x01\0\0\0\0\0\0\0\x03".to_vec();
        psd.extend(1080u32.to_be_bytes());
        psd.extend(1920u32.to_be_bytes());
        psd.extend([0, 8, 0, 3]);
        psd.extend([0; 12]); // nothing in the three sections
        psd.extend([0, 1]);
        psd.extend([0, 2].repeat(1080 * 3));
        psd.extend([0, 7].repeat(1080 * 3));
        assert_eq!(psd_dimensions(&psd), Some((1920, 1080)));
        let kind = "image/vnd.adobe.photoshop";
        assert_eq!(validate_image(kind, &psd), Ok(SaveFormat::Psd));
        assert!(validate_image("image/png", &psd).is_err());
        for cut in [20, 26, 36, 400, psd.len() - 1] {
            assert!(validate_image(kind, &psd[..cut]).is_err());
        }
        psd[14] = 0xff;
        assert!(validate_image(kind, &psd).is_err());
        assert_eq!(suggested_name("絵_wip.psd", SaveFormat::Psd), "絵_wip.psd");
    }

    #[test]
    fn only_the_extension_confirmed_by_the_dialog_can_be_written() {
        assert!(extension_matches(Path::new("picture.PNG"), SaveFormat::Png));
        assert!(extension_matches(
            Path::new("picture.jpeg"),
            SaveFormat::Jpeg
        ));
        assert!(!extension_matches(Path::new("picture"), SaveFormat::Png));
        assert!(!extension_matches(
            Path::new("picture.jpg"),
            SaveFormat::Png
        ));
    }

    #[test]
    fn atomic_write_replaces_existing_file_and_remembers_only_existing_directories() {
        let root = std::env::temp_dir().join(format!(
            "patty-wip-test-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let saved = root.join("saved");
        fs::create_dir(&saved).unwrap();
        let target = saved.join("image.png");
        let state = root.join("directory.json");
        assert_eq!(last_directory(&state), None);
        fs::write(&target, b"old").unwrap();
        write_atomic(&target, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(write_atomic(&saved, b"cannot replace a directory").is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&saved).unwrap().count(), 1);
        write_atomic(&state, &serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(last_directory(&state), Some(saved.clone()));
        fs::remove_dir_all(&saved).unwrap();
        assert_eq!(last_directory(&state), None);
    }

    #[test]
    fn what_the_page_left_stays_until_it_leaves_something_else() {
        keep(b"{}\npicture").unwrap();
        assert!(wip_picture_kept());
        assert_eq!(kept(), b"{}\npicture");
        assert!(keep(&vec![0; MAX_BYTES + 1]).is_err());
        assert_eq!(kept(), b"{}\npicture");
        keep(b"").unwrap();
        assert!(kept().is_empty() && !wip_picture_kept());
    }

    #[test]
    fn image_payload_must_match_its_type_and_size_limit() {
        use image::ImageEncoder;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[0; 4], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        assert_eq!(validate_image("image/png", &png).unwrap(), SaveFormat::Png);
        assert!(validate_image("image/jpeg", &png).is_err());
        assert!(validate_image("image/png", b"").is_err());
        assert!(validate_image("image/png", &vec![0; MAX_BYTES + 1]).is_err());
    }
}
