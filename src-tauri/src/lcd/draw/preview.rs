//! The picture for the window that sets the screen: drawn here, as it is for the device, so that the window
//! needs no drawing of its own. The window hands over its images when they change, and asks for a picture when
//! what it shows changes (its settings, which may not be saved yet, or the minute).

use crate::i18n::t;
use crate::tf;
use std::sync::{Arc, Mutex};

use image::RgbaImage;
use serde_json::Value;

use super::{Icon, Label, Moment, Settings, draw, screen};

/// What the window has read: the chosen picture, the icon of the app in front, the cover of the song.
#[derive(Default)]
struct Images {
    picture: Option<Arc<RgbaImage>>,
    icon: Option<Arc<RgbaImage>>,
    cover: Option<Arc<RgbaImage>>,
}

static IMAGES: Mutex<Images> = Mutex::new(Images {
    picture: None,
    icon: None,
    cover: None,
});

/// The window makes these PNGs from images it has shown; none is larger than this on a side.
#[cfg(test)]
const MOST: u32 = 1024;
/// A PNG of 1024 x 1024, as base64, is not larger than this (RGBA without any compression is 4 MiB).
const MOST_TEXT: usize = 6 * 1024 * 1024;
const PNG: &str = "data:image/png;base64,";

fn read(url: Option<&str>) -> Result<Option<Arc<RgbaImage>>, String> {
    let Some(url) = url else { return Ok(None) };
    let data = url
        .strip_prefix(PNG)
        .ok_or(t("プレビューの画像はPNGにしてください"))?;
    if data.len() > MOST_TEXT {
        return Err(t("プレビューの画像が大きすぎます").into());
    }
    let bytes = crate::icons::base64_decode(data)?;
    let image = super::decode_image(&bytes, image::ImageFormat::Png).map_err(|e| match e {
        image::ImageError::Limits(_) => t("プレビューの画像が大きすぎます").to_string(),
        e => tf!("プレビューの画像を読み込めませんでした: {e}"; e = e),
    })?;
    Ok(Some(Arc::new(image)))
}

/// Which of the images change: "picture", "icon" or "cover". The others are kept.
pub fn set_images(
    slots: &[String],
    picture: Option<&str>,
    icon: Option<&str>,
    cover: Option<&str>,
) -> Result<(), String> {
    let has = |name: &str| slots.iter().any(|s| s == name);
    // Read before the lock is taken: reading may take a while.
    let picture = has("picture").then(|| read(picture)).transpose()?;
    let icon = has("icon").then(|| read(icon)).transpose()?;
    let cover = has("cover").then(|| read(cover)).transpose()?;
    let mut images = IMAGES
        .lock()
        .map_err(|_| t("プレビューの画像を表示できませんでした"))?;
    if let Some(p) = picture {
        images.picture = p;
    }
    if let Some(i) = icon {
        images.icon = i;
    }
    if let Some(c) = cover {
        images.cover = c;
    }
    Ok(())
}

/// When the window closes: nothing of it is kept.
pub fn forget() {
    if let Ok(mut images) = IMAGES.lock() {
        *images = Images::default();
    }
}

/// The moment the window gives, if there is such a moment.
fn moment(now: [u32; 5]) -> Result<Moment, String> {
    let [year, month, day, hour, minute] = now;
    let wrong = || tf!("プレビューの日時が正しくありません: {}", format!("{now:?}"));
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || hour > 23 || minute > 59 {
        return Err(wrong());
    }
    let m = Moment {
        year: year as i32,
        month,
        day: 1,
        hour,
        minute,
    };
    if day == 0 || day > m.days_in_month() {
        return Err(wrong());
    }
    Ok(Moment { day, ..m })
}

/// RGBA, 240 x 240. `now`: [year, month, day, hour, minute] where the window is. `profile`: { name, dots, image }
/// (image: whether its icon was handed over). `song`: the name of the song that plays.
pub fn picture(
    settings: &Value,
    now: [u32; 5],
    profile: Option<&Value>,
    song: Option<&str>,
) -> Result<Vec<u8>, String> {
    let moment = moment(now)?;
    // Held only while the images are taken: drawing does not keep the next ones waiting.
    let (picture, icon, cover) = {
        let images = IMAGES
            .lock()
            .map_err(|_| t("プレビューを表示できませんでした"))?;
        (
            images.picture.clone(),
            images.icon.clone(),
            images.cover.clone(),
        )
    };
    let profile = profile.and_then(|p| {
        Some(Label {
            name: p["name"].as_str()?.to_string(),
            image: if p["image"].as_bool() == Some(true) {
                icon.as_deref()
            } else {
                None
            },
            dots: match p["dots"].as_str() {
                Some("laptop") => Some(Icon::Laptop),
                Some("monitor") => Some(Icon::Monitor),
                _ => None,
            },
            ..Label::default()
        })
    });
    let settings = Settings::from_json(settings);
    let state = screen(
        &settings,
        moment,
        profile,
        picture.as_deref(),
        cover.as_deref(),
        song,
    );
    Ok(draw(&state).rgba())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_picture_for_the_window() {
        let out = picture(
            &json!({ "main": "clock", "top": "profile" }),
            [2026, 12, 21, 9, 5],
            Some(&json!({ "name": "Photoshop" })),
            None,
        )
        .unwrap();
        assert_eq!(out.len(), 240 * 240 * 4);
        assert!(out.chunks(4).any(|p| p[0] > 200), "something is written");
        let off = picture(
            &json!({ "main": "clock", "light": "off" }),
            [2026, 12, 21, 9, 5],
            None,
            None,
        )
        .unwrap();
        assert!(off.chunks(4).all(|p| p[..3] == [0, 0, 0]));
    }

    #[test]
    fn only_png_is_taken() {
        assert!(read(Some("data:image/jpeg;base64,AAAA")).is_err());
        assert!(read(None).unwrap().is_none());
        assert!(read(Some(&format!("{PNG}{}", "A".repeat(MOST_TEXT + 4)))).is_err());
    }

    #[test]
    fn a_large_png_is_refused_from_its_header() {
        let mut png = Vec::new();
        image::RgbaImage::new(MOST + 1, 1)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let url = format!("{PNG}{}", crate::icons::base64_encode(&png));
        assert_eq!(
            read(Some(&url)).unwrap_err(),
            "プレビューの画像が大きすぎます"
        );
        let mut small = Vec::new();
        image::RgbaImage::new(4, 4)
            .write_to(
                &mut std::io::Cursor::new(&mut small),
                image::ImageFormat::Png,
            )
            .unwrap();
        assert!(
            read(Some(&format!(
                "{PNG}{}",
                crate::icons::base64_encode(&small)
            )))
            .unwrap()
            .is_some()
        );
    }

    #[test]
    fn only_real_days() {
        assert!(moment([2026, 2, 29, 0, 0]).is_err());
        assert!(moment([2028, 2, 29, 0, 0]).is_ok());
        assert!(moment([u32::MAX, 1, 1, 0, 0]).is_err());
        assert!(moment([2026, 13, 1, 0, 0]).is_err());
        assert!(moment([2026, 1, u32::MAX, 0, 0]).is_err());
        assert!(moment([2026, 1, 1, 24, 0]).is_err());
        assert!(Moment::weekday_of(i32::MAX, 12, 31) < 7);
    }
}
