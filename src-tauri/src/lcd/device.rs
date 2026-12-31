//! Inputs to the device renderer, owned by the tick thread.

use super::draw::{self, Foot, Icon, Label, Main, Moment, Settings, Top};
use super::{DIMMEST, LCD, Lcd, Picture, nudge};
use crate::i18n::t;
use crate::{config::COMMON_PROFILE, icons, music, runtime::Shared};
use image::RgbaImage;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use tauri::Manager;

static MUSIC_CHANGED: AtomicBool = AtomicBool::new(false);

pub fn music_changed() {
    MUSIC_CHANGED.store(true, Ordering::Release);
    nudge();
}

fn image_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", icons::base64_encode(bytes))
}

fn read_image(url: &str) -> Option<RgbaImage> {
    use image::ImageFormat::{Jpeg, Png};
    if url == "lcd-patty.png" {
        return draw::decode_image(include_bytes!("../../../src/lcd-patty.png"), Png).ok();
    }
    let (format, data) = if let Some(data) = url.strip_prefix("data:image/png;base64,") {
        (Png, data)
    } else {
        (Jpeg, url.strip_prefix("data:image/jpeg;base64,")?)
    };
    if data.len() > super::STORE_MAX {
        return None;
    }
    draw::decode_image(&icons::base64_decode(data).ok()?, format).ok()
}

#[derive(Default)]
struct ImageSlot {
    url: Option<String>,
    image: Option<RgbaImage>,
}

impl ImageSlot {
    fn replace(&mut self, url: Option<&str>) -> bool {
        if self.url.as_deref() == url {
            return false;
        }
        self.image = url.and_then(read_image);
        self.url = url.map(str::to_owned);
        true
    }
}

type Song = Result<(Option<music::Playing>, bool), String>;

#[derive(Default)]
struct Music {
    song: Value,
    pending: Option<mpsc::Receiver<Song>>,
    next: Option<Instant>,
    retries: u8,
    wanted: bool,
}

impl Music {
    fn take_song(&mut self, result: Song) {
        match result {
            Ok((Some(mut song), retry_cover)) => {
                let same = self.song["id"].as_str() == Some(&song.id);
                if !same {
                    self.retries = 0;
                }
                if same && song.art.is_none() {
                    song.art = self.song["art"].as_str().map(str::to_owned);
                }
                if retry_cover {
                    self.next = Some(Instant::now() + Duration::from_secs(10));
                } else if cfg!(target_os = "windows") && song.art.is_none() && self.retries < 3 {
                    self.next = Some(Instant::now() + Duration::from_secs(1 << self.retries));
                    self.retries += 1;
                }
                self.song = json!(song);
            }
            // A player that is just starting has no song yet, or does not answer.
            Ok((None, _)) => {
                self.song = Value::Null;
                self.ask_again_soon();
            }
            Err(e) => {
                self.song = json!({"error": e});
                self.ask_again_soon();
            }
        }
    }

    /// A few times only: a player at rest is asked every minute.
    fn ask_again_soon(&mut self) {
        if self.retries < 3 {
            self.next = Some(Instant::now() + Duration::from_secs(2 << self.retries));
            self.retries += 1;
        }
    }

    fn update(&mut self, wanted: bool) -> Duration {
        let changed = MUSIC_CHANGED.swap(false, Ordering::AcqRel);
        if wanted != self.wanted || changed {
            self.next = None;
            self.retries = 0;
        }
        if !wanted {
            #[cfg(target_os = "windows")]
            if self.wanted {
                music::stop_watch();
            }
            self.wanted = false;
            return Duration::MAX;
        }
        self.wanted = true;
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return Duration::MAX,
                Err(_) => Err(t("曲情報を取得できませんでした").into()),
            };
            self.pending = None;
            // A change during the query supersedes this answer.
            if self.next.is_some() {
                self.take_song(result);
            }
        }
        if self.next.is_none_or(|t| Instant::now() >= t) {
            #[cfg(target_os = "windows")]
            music::watch_windows(music_changed);
            let known = (!cfg!(target_os = "windows") && self.song["art"].is_string())
                .then(|| self.song["id"].as_str())
                .flatten()
                .map(str::to_owned);
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            // A player can wait for permission. The clock and profile keep updating.
            tauri::async_runtime::spawn_blocking(move || {
                let result = music::playing(known.as_deref());
                let _ = tx.send(result);
                nudge();
            });
            self.next = Some(Instant::now() + super::until_next_minute());
        }
        self.next.map_or(Duration::MAX, |t| {
            t.saturating_duration_since(Instant::now())
        })
    }
}

#[derive(Default)]
pub(super) struct Device {
    profile_id: Option<String>,
    picture: ImageSlot,
    icon: ImageSlot,
    cover: ImageSlot,
    music: Music,
    last: Option<(Settings, Option<Moment>, u8)>,
}

/// Whether the song has to be known: the device shows it, or the window for the screen does, which
/// shows the strips as they were chosen also while the MASTER knob leaves them out.
fn needs_song(saved: &Value, window_open: bool) -> bool {
    let shows = |set: &Value| {
        let set = Settings::from_json(set);
        !set.off
            && (set.main == Some(Main::Jacket)
                || set.top == Some(Top::Song)
                || set.foot == Some(Foot::Song))
    };
    let saved = super::or_first(saved);
    shows(&saved) || (window_open && super::with_strips(&saved).is_some_and(|all| shows(&all)))
}

impl Device {
    fn profile(&mut self, lcd: &Lcd) -> (String, Option<String>, Option<Icon>) {
        if let Some(id) = lcd.front_profile() {
            self.profile_id = Some(id);
        }
        let app_profile = lcd.app.try_state::<Arc<Shared>>().and_then(|shared| {
            let rt = shared.rt.lock().unwrap_or_else(|p| p.into_inner());
            let p = rt.config.profile(self.profile_id.as_deref()?)?;
            (p.id != COMMON_PROFILE).then(|| {
                (
                    p.name.clone(),
                    p.app
                        .as_deref()
                        .filter(|a| !a.is_empty())
                        .unwrap_or(&p.name)
                        .to_owned(),
                )
            })
        });
        if let Some((name, app)) = app_profile {
            return (name, crate::menus::app_icon(&app), None);
        }
        let (bytes, icon): (&[u8], _) = if cfg!(target_os = "macos") {
            (include_bytes!("laptop.png"), Icon::Laptop)
        } else {
            (include_bytes!("monitor.png"), Icon::Monitor)
        };
        (t("標準").into(), Some(image_url(bytes)), Some(icon))
    }

    fn draw_frame(&self, settings: &Settings, now: Moment, profile: Label<'_>) -> draw::Canvas {
        let screen = draw::screen(
            settings,
            now,
            Some(profile),
            self.picture.image.as_ref(),
            self.cover.image.as_ref(),
            self.music.song["name"].as_str(),
        );
        draw::draw(&screen)
    }

    pub(super) fn update(&mut self, lcd: &Lcd, active: bool) -> Duration {
        let window_open = lcd.app.get_webview_window(crate::LCD_WINDOW).is_some();
        let (settings, light, picture, needs_song) = {
            let store = lcd.store();
            let saved = &store.settings;
            let settings = Settings::from_json(&super::or_first(saved));
            let light = if settings.off {
                DIMMEST
            } else {
                saved["light"].as_u64().filter(|v| *v <= 2).unwrap_or(0) as u8
            };
            let index = saved["image"].as_u64().filter(|i| *i < 5).unwrap_or(0) as usize;
            let picture = match saved["images"].as_array() {
                Some(images) => images.get(index).and_then(Value::as_str),
                None if index == 0 => Some("lcd-patty.png"),
                None => None,
            };
            let needs_song = needs_song(saved, window_open);
            (settings, light, picture.map(str::to_owned), needs_song)
        };
        let delay = self.music.update(active && needs_song);
        if !active {
            return delay;
        }
        let (name, url, dots) = self.profile(lcd);
        let live = json!({"name":name, "image":url, "dots": dots.map(|i| if i == Icon::Laptop {"laptop"} else {"monitor"}), "song": self.music.song});
        let live_changed = {
            let mut store = lcd.store();
            if store.profile == live {
                false
            } else {
                store.profile = live.clone();
                true
            }
        };
        if live_changed && window_open {
            lcd.emit(crate::LCD_WINDOW, "lcd-live", json!({"profile":live}));
        }
        self.icon.replace(url.as_deref());
        self.cover.replace(self.music.song["art"].as_str());
        let picture_changed = self.picture.replace(picture.as_deref());
        let t = crate::actions::local_now();
        let now = Moment {
            year: t.year,
            month: t.month,
            day: t.day,
            hour: t.hour,
            minute: t.minute,
        };
        let key = (settings, (!settings.off).then_some(now), light);
        if self.last == Some(key) && !live_changed && !picture_changed {
            return delay;
        }
        self.last = Some(key);
        let profile = Label {
            name,
            image: self.icon.image.as_ref(),
            dots,
            ..Label::default()
        };
        let canvas = self.draw_frame(&settings, now, profile);
        let pixels = Arc::new(canvas.rgb565());
        lcd.update(|state| {
            state.picture = Some(Picture { pixels, light });
            state.settled = false;
        });
        let blank = !settings.off && settings.main.is_none() && settings.foot.is_none();
        if !put_on(
            &mut lcd.board.lock().unwrap_or_else(|p| p.into_inner()),
            canvas,
            Marks {
                blank,
                off: settings.off,
            },
        ) {
            return delay;
        }
        crate::float::screen_changed();
        if lcd.app.get_webview_window("main").is_some() {
            lcd.emit("main", "lcd-picture", ());
        }
        delay
    }
}

/// What the picture alone does not tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// Only the strip above is used.
    blank: bool,
    /// Set to off.
    off: bool,
}

/// Replaces what is on `board`. False when that looks the same, as every minute without a clock: then the windows
/// that show it have nothing to draw.
fn put_on(
    board: &mut Option<(Arc<draw::Canvas>, Marks)>,
    canvas: draw::Canvas,
    marks: Marks,
) -> bool {
    if (board.as_ref()).is_some_and(|(shown, was)| **shown == canvas && *was == marks) {
        return false;
    }
    *board = Some((Arc::new(canvas), marks));
    true
}

/// The picture as a data URL, whether only the strip above is used, whether its window is offered,
/// what to tell about the firmware, with its name, whether the MASTER knob can be used, whether the
/// screen is set to off, and whether the upper and the lower strip are in use.
pub type Board = (
    Option<String>,
    bool,
    bool,
    Option<(super::FirmwareNotice, String)>,
    bool,
    bool,
    (bool, bool),
);

pub fn board() -> Result<Board, String> {
    let Some(lcd) = LCD.get() else {
        let strips = super::strips(&Value::Null);
        return Ok((None, false, false, None, false, false, strips));
    };
    let (shown, notice, master) = (lcd.shown(), lcd.firmware_notice(), lcd.has_master());
    let strips = super::strips(&lcd.store().settings);
    let saved = lcd.board.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let Some((canvas, marks)) = saved else {
        return Ok((None, false, shown, notice, master, false, strips));
    };
    let bytes = canvas.png()?;
    let picture = Some(image_url(&bytes));
    let blank = marks.blank;
    Ok((picture, blank, shown, notice, master, marks.off, strips))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    #[test]
    fn a_song_in_a_hidden_strip_is_known_while_the_window_is_open() {
        let hidden = json!({"main": "clock", "foot": "song", "footHidden": true});
        assert!(!needs_song(&hidden, false));
        assert!(needs_song(&hidden, true));
        let shown = json!({"main": "clock", "foot": "song"});
        assert!(needs_song(&shown, false) && needs_song(&shown, true));
        for none in [
            json!({"main": "clock", "topHidden": true, "footHidden": true}),
            json!({"main": "clock", "foot": "song", "footHidden": true, "light": "off"}),
        ] {
            assert!(!needs_song(&none, true));
        }
    }

    #[test]
    fn device_and_preview_agree_without_a_window() {
        let d = Device::default();
        let now = Moment {
            year: 2026,
            month: 12,
            day: 21,
            hour: 12,
            minute: 30,
        };
        let settings = json!({"main": "clock", "top": "profile"});
        let profile = Label {
            name: "Photoshop".into(),
            ..Label::default()
        };
        let frame = d.draw_frame(&Settings::from_json(&settings), now, profile);
        let preview = draw::preview::picture(
            &settings,
            [2026, 12, 21, 12, 30],
            Some(&json!({"name":"Photoshop"})),
            None,
        )
        .unwrap();
        let rgb565: Vec<_> = preview
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let color = (u16::from(p[0] >> 3) << 11)
                    | (u16::from(p[1] >> 2) << 5)
                    | u16::from(p[2] >> 3);
                color.to_be_bytes()
            })
            .collect();
        assert_eq!(frame.rgb565(), rgb565);
    }

    #[test]
    fn only_a_picture_that_looks_different_is_put_on_the_board() {
        let d = Device::default();
        let mut board = None;
        let mut minute = |settings: Value, minute| {
            let now = Moment {
                year: 2026,
                month: 12,
                day: 21,
                hour: 12,
                minute,
            };
            let settings = Settings::from_json(&settings);
            put_on(
                &mut board,
                d.draw_frame(&settings, now, Label::default()),
                Marks::default(),
            )
        };
        let (still, clock) = (json!({"main": "picture"}), json!({"main": "clock"}));
        assert!(minute(still.clone(), 30));
        assert!(!minute(still.clone(), 31));
        assert!(minute(clock.clone(), 31));
        assert!(minute(clock, 32));
        assert!(minute(still, 32));
        // Whether it is blank is told too.
        let canvas = || draw::Canvas::of_one_color([255; 3]);
        let (blank, off) = (
            Marks {
                blank: true,
                off: false,
            },
            Marks {
                blank: false,
                off: true,
            },
        );
        assert!(put_on(&mut board, canvas(), Marks::default()));
        assert!(put_on(&mut board, canvas(), blank));
        assert!(!put_on(&mut board, canvas(), blank));
        assert!(put_on(&mut board, canvas(), off));
    }

    #[test]
    fn device_reads_its_images_without_a_page() {
        let mut slot = ImageSlot::default();
        assert!(slot.replace(Some("lcd-patty.png")));
        assert!(slot.image.is_some());
        assert!(!slot.replace(Some("lcd-patty.png")));
        for png in [
            include_bytes!("laptop.png").as_slice(),
            include_bytes!("monitor.png"),
        ] {
            assert_eq!(read_image(&image_url(png)).unwrap().dimensions(), (24, 24));
        }
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&[0; 1025], 1025, 1, image::ExtendedColorType::L8)
            .unwrap();
        assert!(read_image(&image_url(&bytes)).is_none());
        assert!(slot.replace(None));
        assert!(slot.image.is_none());
    }
}
