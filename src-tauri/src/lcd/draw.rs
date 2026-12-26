//! Draws the screen of the FM-1 (240 x 240) from what `screen()` in src/js/lcd-state.js gives:
//! the same rules as src/js/lcd-draw.js, without a page. Nothing here uses the device or a window.
//!
//! The page measures its letters with `measureText`; here they are measured from the same font files
//! (src-tauri/fonts/lcd, made from the woff2 in src/fonts). The strips of the round look use the font of
//! the system, as the page does: it is read from the system when it can be found.

use image::RgbaImage;
use image::imageops::{self, FilterType};
use rustybuzz::ttf_parser::{self, GlyphId, OutlineBuilder, Tag};
use rustybuzz::{Face as Shaper, UnicodeBuffer, Variation};
use std::sync::OnceLock;

use crate::config::Preset;

pub mod preview;
#[cfg(target_os = "macos")]
mod system_text;

pub const SIZE: usize = 240;
const SIDE: f32 = SIZE as f32;
type Rgb = [u8; 3];
const WHITE: Rgb = [0xF0, 0xF4, 0xFF];
const DIM: Rgb = [0xA9, 0xAF, 0xBD];
const BLACK: Rgb = [0, 0, 0];
const ACCENT: Rgb = [0xF2, 0x60, 0x1F];
/// As thin as 12 rows of dots two pixels large; a "g" would touch the edge of the screen in a thinner one (owner 12-23).
/// The rim of the screen is black and wide: the letters of a strip may come close to its edges.
const STRIP: f32 = 22.0;
const BELOW: f32 = SIDE - STRIP;
const ON_STRIP: f32 = STRIP / 2.0;
const KNOB_LEFT: f32 = SIDE - 22.0;
const KNOB_FACE: Rgb = [0x47, 0x4C, 0x58];
const UNLIT: Rgb = [0x5A, 0x5F, 0x6B];
const ICON: f32 = 18.0;
/// A mark made of dots: 12 of them, 2 px each. The last row is empty, so it may go past the strip.
const DOT_ICON: f32 = 24.0;
const WEEK: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
const WEEK_EN: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// Decode LCD inputs with the same bounds for the preview and device.
pub(super) fn decode_image(
    bytes: &[u8],
    format: image::ImageFormat,
) -> image::ImageResult<RgbaImage> {
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode()?.into_rgba8())
}

// ---------- what is drawn ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Main {
    Clock,
    Calendar,
    Picture,
    Jacket,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Top {
    Profile,
    Date,
    Song,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Foot {
    Clock,
    Song,
}

/// The icons a strip can have before its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Laptop,
    Monitor,
    Music,
}

/// A local time, to the minute.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Moment {
    /// 0 is Sunday.
    fn weekday_of(year: i32, month: u32, day: u32) -> usize {
        const T: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = i64::from(year) - i64::from(month < 3);
        (y + y.div_euclid(4) - y.div_euclid(100)
            + y.div_euclid(400)
            + T[month.clamp(1, 12) as usize - 1]
            + i64::from(day))
        .rem_euclid(7) as usize
    }
    fn weekday(&self) -> usize {
        Self::weekday_of(self.year, self.month, self.day)
    }
    fn days_in_month(&self) -> u32 {
        match self.month {
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
}

/// A name on a strip, and the image or the icon before it.
#[derive(Clone, Debug, Default)]
pub struct Label<'a> {
    pub name: String,
    pub image: Option<&'a RgbaImage>,
    pub mark: Option<Icon>,
    /// The icon to use in place of the image when all is made of dots.
    pub dots: Option<Icon>,
    /// It has characters that only the font of the system has.
    pub plain: bool,
}

/// The MASTER knob at the end of the strip above (A-07).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Knob {
    /// The side it is turned to.
    pub at: Preset,
    /// The side of the preset in use: that of the first one when none was made for where it is turned to.
    pub used: Preset,
}

/// What `screen()` gives: what the screen shows at a moment. With nothing chosen, it is all black (as when off).
#[derive(Clone, Debug)]
pub struct Screen<'a> {
    /// 0 round, 1 gothic, 2 dots.
    pub face: usize,
    pub main: Option<Main>,
    pub foot: Option<Foot>,
    /// The first day of the week: 0 Sunday, 1 Monday.
    pub start: usize,
    pub half: bool,
    pub english: bool,
    pub week: bool,
    pub full: bool,
    pub now: Moment,
    pub profile: Option<Label<'a>>,
    /// The strip above shows the date and the time, laid out as the one below: date left, time right.
    pub top_date: bool,
    pub below: Option<Label<'a>>,
    pub image: Option<&'a RgbaImage>,
    pub cover: Option<&'a RgbaImage>,
    pub knob: Option<Knob>,
}

impl Screen<'_> {
    /// The knob goes with the name of the app: beside the time or a song it says nothing about them.
    pub fn with_knob(self, settings: &Settings, knob: Option<Knob>) -> Self {
        Screen {
            knob: knob.filter(|_| settings.top == Some(Top::Profile)),
            ..self
        }
    }
}

/// What the screen is set to (src/js/lcd-state.js, after `readSettings`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub face: usize,
    pub top: Option<Top>,
    pub main: Option<Main>,
    pub foot: Option<Foot>,
    pub start: usize,
    pub half: bool,
    pub english: bool,
    pub week: bool,
    pub full: bool,
    pub off: bool,
}

impl Settings {
    /// What the page keeps (src/js/lcd-state.js, after `readSettings`); anything unknown is left out.
    pub fn from_json(set: &serde_json::Value) -> Self {
        let str_of = |k: &str| set[k].as_str();
        let main = match str_of("main") {
            Some("clock") => Some(Main::Clock),
            Some("calendar") => Some(Main::Calendar),
            Some("picture") => Some(Main::Picture),
            Some("jacket") => Some(Main::Jacket),
            Some(s) if !s.is_empty() => Some(Main::Clock),
            _ => None,
        };
        // The same thing is shown in one place only (src/js/lcd-state.js): the middle first, then
        // the strip above. The clock and the date with the time are one thing.
        let time_in_main = main == Some(Main::Clock);
        let top = match str_of("top") {
            Some("profile") => Some(Top::Profile),
            Some("date") if !time_in_main => Some(Top::Date),
            Some("song") => Some(Top::Song),
            _ => None,
        };
        let foot = match str_of("foot") {
            Some("clock") if !time_in_main && top != Some(Top::Date) => Some(Foot::Clock),
            Some("song") if top != Some(Top::Song) => Some(Foot::Song),
            _ => None,
        };
        Self {
            face: set["face"].as_u64().filter(|f| *f <= 2).unwrap_or(0) as usize,
            top,
            main,
            foot,
            start: usize::from(set["start"].as_u64() == Some(1)),
            half: set["half"].as_bool().unwrap_or(false),
            english: set["english"].as_bool().unwrap_or(false),
            week: set["week"].as_bool().unwrap_or(false),
            full: set["full"].as_bool().unwrap_or(false),
            off: str_of("light") == Some("off"),
        }
    }
}

/// Every character in the fonts of the other two looks (`DEVICE_TEXT`); a name with any other is `plain`.
fn in_device_text(c: char) -> bool {
    matches!(c as u32, 0x20..=0x7E | 0x3041..=0x3096 | 0x30A1..=0x30FC)
        || "年月火水木金土日時間分午前後共通全体…".contains(c)
}

fn named(label: Label<'_>) -> Label<'_> {
    let plain = label.name.chars().any(|c| !in_device_text(c));
    Label { plain, ..label }
}

/// `screen()` of src/js/lcd-state.js. `profile`: the name of the app in front, with its image. `song`: the name of the song that plays.
pub fn screen<'a>(
    settings: &Settings,
    now: Moment,
    profile: Option<Label<'a>>,
    image: Option<&'a RgbaImage>,
    cover: Option<&'a RgbaImage>,
    song: Option<&str>,
) -> Screen<'a> {
    let blank = Screen {
        face: settings.face,
        main: None,
        foot: None,
        start: settings.start,
        half: settings.half,
        english: settings.english,
        week: settings.week,
        full: settings.full,
        now,
        profile: None,
        top_date: false,
        below: None,
        image: None,
        cover: None,
        knob: None,
    };
    if settings.off {
        return blank;
    }
    let song_label = || {
        // Nothing plays: the strip stays, with the note alone.
        Some(named(Label {
            name: song.unwrap_or_default().to_string(),
            mark: Some(Icon::Music),
            dots: Some(Icon::Music),
            ..Label::default()
        }))
    };
    let above = match settings.top {
        Some(Top::Profile) => profile.filter(|p| !p.name.is_empty()).map(named),
        Some(Top::Song) => song_label(),
        Some(Top::Date) => Some(Label {
            name: format!(
                "{}  {}",
                date(&now, settings.english),
                in_words(clock(now.hour, now.minute, settings.half, settings.english))
            ),
            ..Label::default()
        }),
        None => None,
    };
    Screen {
        main: settings.main,
        foot: settings.foot,
        profile: above,
        top_date: settings.top == Some(Top::Date),
        below: (settings.foot == Some(Foot::Song))
            .then(song_label)
            .flatten(),
        image,
        cover,
        ..blank
    }
}

/// A time of day as (午前 or 午後 (AM or PM), "3:05"); the first is empty on a 24-hour clock.
/// The hour after midnight and after noon is 午前0:05 and 午後0:05, but AM 12:05 and PM 12:05.
fn clock(h: u32, m: u32, half: bool, english: bool) -> (&'static str, String) {
    if !half {
        return ("", format!("{h}:{m:02}"));
    }
    let names = if english {
        ["AM", "PM"]
    } else {
        ["午前", "午後"]
    };
    let hour = if english && h.is_multiple_of(12) {
        12
    } else {
        h % 12
    };
    (names[usize::from(h >= 12)], format!("{hour}:{m:02}"))
}

/// "午前 0:05" or "AM 12:05"; "0:05" on a 24-hour clock.
fn in_words((half, time): (&str, String)) -> String {
    if half.is_empty() {
        time
    } else {
        format!("{half} {time}")
    }
}

fn date(d: &Moment, english: bool) -> String {
    if english {
        format!("{}/{} {}", d.month, d.day, WEEK_EN[d.weekday()])
    } else {
        format!("{}月{}日 ({})", d.month, d.day, WEEK[d.weekday()])
    }
}

/// The weeks of the month `d` is in; a week begins on `start`. 0 is an empty place.
fn weeks(d: &Moment, start: usize) -> Vec<[u32; 7]> {
    let lead = (Moment::weekday_of(d.year, d.month, 1) + 7 - start) % 7;
    let last = d.days_in_month();
    let count = (lead as u32 + last).div_ceil(7);
    (0..count)
        .map(|w| {
            std::array::from_fn(|i| {
                let n = (w * 7 + i as u32 + 1).wrapping_sub(lead as u32);
                if (1..=last).contains(&n) { n } else { 0 }
            })
        })
        .collect()
}

/// `Math.round` of JavaScript: halves go up, also below zero.
fn js_round(v: f32) -> f32 {
    (v + 0.5).floor()
}

// ---------- the picture ----------

/// 240 x 240, RGB, 8 bits each, as the canvas keeps it.
#[derive(Clone)]
pub struct Canvas {
    px: Vec<Rgb>,
}

impl Canvas {
    fn new() -> Self {
        Self {
            px: vec![BLACK; SIZE * SIZE],
        }
    }

    fn blend(&mut self, x: i32, y: i32, color: Rgb, a: f32) {
        if a <= 0.0 || !(0..SIZE as i32).contains(&x) || !(0..SIZE as i32).contains(&y) {
            return;
        }
        let a = a.min(1.0);
        let dst = &mut self.px[y as usize * SIZE + x as usize];
        for i in 0..3 {
            dst[i] = (f32::from(color[i]) * a + f32::from(dst[i]) * (1.0 - a)).round() as u8;
        }
    }

    /// Every pixel in the box, with how much of it `cover` says is inside.
    fn shade(
        &mut self,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        color: Rgb,
        cover: impl Fn(f32, f32) -> f32,
    ) {
        let (left, top) = (x0.floor().max(0.0) as i32, y0.floor().max(0.0) as i32);
        let (right, bottom) = (x1.ceil().min(SIDE) as i32, y1.ceil().min(SIDE) as i32);
        for y in top..bottom {
            for x in left..right {
                self.blend(
                    x,
                    y,
                    color,
                    cover(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0),
                );
            }
        }
    }

    /// `fillRect`: each pixel as much as the box covers it.
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        let part = |p: f32, from: f32, to: f32| ((p + 0.5).min(to) - (p - 0.5).max(from)).max(0.0);
        self.shade((x, y, x + w, y + h), color, |px, py| {
            part(px, x, x + w) * part(py, y, y + h)
        });
    }

    /// `roundRect` and `fill`.
    fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgb) {
        if r <= 0.0 {
            return self.rect(x, y, w, h, color);
        }
        let (cx, cy, hw, hh) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        self.shade((x, y, x + w, y + h), color, |px, py| {
            let (qx, qy) = ((px - cx).abs() - (hw - r), (py - cy).abs() - (hh - r));
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            0.5 - d
        });
    }

    /// `drawImage` of the middle square of `image` (or all of it) into a square at (x, y) of side `side`.
    fn image(&mut self, image: &RgbaImage, x: i32, y: i32, side: u32, crop: bool) {
        let (w, h) = image.dimensions();
        let small = if crop {
            let s = w.min(h);
            let middle = imageops::crop_imm(image, (w - s) / 2, (h - s) / 2, s, s).to_image();
            imageops::resize(&middle, side, side, FilterType::Triangle)
        } else {
            imageops::resize(image, side, side, FilterType::Triangle)
        };
        for (i, j, p) in small.enumerate_pixels() {
            self.blend(
                x + i as i32,
                y + j as i32,
                [p[0], p[1], p[2]],
                f32::from(p[3]) / 255.0,
            );
        }
    }

    pub fn rgba(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect()
    }

    /// As the screen takes it: RGB565, high byte first (`rgb565` of src/js/lcd-state.js).
    pub fn rgb565(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|p| {
                let v = (u16::from(p[0]) >> 3) << 11
                    | (u16::from(p[1]) >> 2) << 5
                    | u16::from(p[2]) >> 3;
                v.to_be_bytes()
            })
            .collect()
    }
}

// ---------- fonts ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FontId {
    Fredoka,
    Rounded,
    Inter,
    Noto,
    DotGothic,
    Misaki,
    /// `system-ui` at 600.
    System,
    /// What the system uses for Japanese: Hiragino Sans.
    SystemJa,
}
const FONT_COUNT: usize = 8;

struct Font {
    shaper: Shaper<'static>,
}

fn fonts() -> &'static [Option<Font>; FONT_COUNT] {
    static FONTS: OnceLock<[Option<Font>; FONT_COUNT]> = OnceLock::new();
    FONTS.get_or_init(|| {
        let bundled =
            |data: &'static [u8]| Shaper::from_slice(data, 0).map(|shaper| Font { shaper });
        [
            bundled(include_bytes!("../../fonts/lcd/Fredoka-600.ttf")),
            bundled(include_bytes!("../../fonts/lcd/MPLUSRounded1c-800.ttf")),
            bundled(include_bytes!("../../fonts/lcd/Inter-500.ttf")),
            bundled(include_bytes!("../../fonts/lcd/NotoSansJP-500.ttf")),
            bundled(include_bytes!("../../fonts/lcd/DotGothic16.ttf")),
            bundled(include_bytes!(
                "../../../src/fonts/misaki/misaki_gothic_2nd.ttf"
            )),
            // The page asks for 600. ttf-parser reads no outlines from SF (SFNS.ttf, variable): on macOS Core Text
            // draws these letters (system_text.rs), and a font without outlines is left out here.
            system_font(SYSTEM_UI, &[])
                .filter(has_outlines)
                .map(|mut shaper| {
                    shaper.set_variations(&[Variation {
                        tag: Tag::from_bytes(b"wght"),
                        value: 600.0,
                    }]);
                    Font { shaper }
                }),
            system_font(SYSTEM_JA, SYSTEM_JA_FAMILIES)
                .filter(|shaper| shaper.glyph_index('漢').is_some())
                .map(|shaper| Font { shaper }),
        ]
    })
}

// On macOS Core Text draws `system-ui` (system_text.rs): SF is not read here.
#[cfg(target_os = "macos")]
const SYSTEM_UI: &[&str] = &[];
#[cfg(target_os = "macos")]
const SYSTEM_JA: &[&str] = &["/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc"];
#[cfg(target_os = "macos")]
const SYSTEM_JA_FAMILIES: &[&str] = &["Hiragino Sans"];
// Not checked on Windows: what the page gets for `system-ui` there is assumed to be Segoe UI.
#[cfg(target_os = "windows")]
const SYSTEM_UI: &[&str] = &["seguisb.ttf"];
#[cfg(target_os = "windows")]
const SYSTEM_JA: &[&str] = &["YuGothB.ttc"];
// Not checked on Windows: the family names in YuGothB.ttc.
#[cfg(target_os = "windows")]
const SYSTEM_JA_FAMILIES: &[&str] = &["Yu Gothic UI", "Yu Gothic"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_UI: &[&str] = &[];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_JA: &[&str] = &[];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_JA_FAMILIES: &[&str] = &[];

/// More letters than any strip can show: the narrowest letter is wider than 2 px, the strip 208 px.
const MOST_ON_STRIP: usize = 100;

/// Where a font of the system is. On Windows a bare file name is looked up in the Fonts folder of
/// the Windows folder, which need not be on drive C.
fn font_path(p: &str) -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    if !p.contains('\\') {
        let windows = std::env::var_os("WINDIR")
            .or_else(|| std::env::var_os("SystemRoot"))
            .unwrap_or_else(|| "C:\\Windows".into());
        return std::path::Path::new(&windows).join("Fonts").join(p);
    }
    std::path::PathBuf::from(p)
}

/// A font of the system, kept for as long as the app runs. Of a collection, the one whose family starts with one of `families`.
fn system_font(paths: &[&str], families: &[&str]) -> Option<Shaper<'static>> {
    let data: &'static [u8] = paths
        .iter()
        .find_map(|p| std::fs::read(font_path(p)).ok())
        .map(|d| &*Box::leak(d.into_boxed_slice()))?;
    let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
    (0..count).find_map(|i| {
        let shaper = Shaper::from_slice(data, i)?;
        // Every family record: a collection can name itself in Japanese first and in English after.
        let named = families.is_empty()
            || shaper
                .names()
                .into_iter()
                .filter(|n| n.name_id == ttf_parser::name_id::FAMILY)
                .filter_map(|n| n.to_string())
                .any(|family| families.iter().any(|f| family.starts_with(f)));
        named.then_some(shaper)
    })
}

/// Whether the letters of `shaper` can be drawn here.
fn has_outlines(shaper: &Shaper<'static>) -> bool {
    shaper
        .glyph_index('A')
        .and_then(|g| shaper.glyph_bounding_box(g))
        .is_some()
}

fn font(id: FontId) -> Option<&'static Font> {
    fonts()[id as usize].as_ref().or_else(|| {
        // A Windows without the Japanese fonts (an English one) has no Yu Gothic, and the
        // font of the system can be elsewhere than C:\Windows: draw with the bundled ones
        // instead of leaving the letters out.
        let stand_in = match id {
            FontId::System => FontId::Inter,
            FontId::SystemJa => FontId::Noto,
            _ => return None,
        };
        fonts()[stand_in as usize].as_ref()
    })
}

/// A font as `ctx.font` names it: the families in order, at a size.
#[derive(Clone, Copy, Debug)]
struct Spec {
    list: &'static [FontId],
    size: f32,
}

/// One of the three looks of the text (`FACES`): families, and the size they are sharp in.
struct Style {
    list: &'static [FontId],
    step: Option<f32>,
}

impl Style {
    fn at(&self, n: f32) -> Spec {
        let size = self
            .step
            .map_or(n, |step| js_round(n / step).max(1.0) * step);
        Spec {
            list: self.list,
            size,
        }
    }
}

struct Look {
    digits: Style,
    text: Style,
    pill: Style,
    gap: Option<f32>,
    dots: bool,
}

const LOOKS: [Look; 3] = [
    Look {
        digits: Style {
            list: &[FontId::Fredoka],
            step: None,
        },
        text: Style {
            list: &[FontId::Rounded, FontId::SystemJa],
            step: None,
        },
        pill: Style {
            list: &[FontId::System, FontId::SystemJa],
            step: None,
        },
        gap: None,
        dots: false,
    },
    Look {
        digits: Style {
            list: &[FontId::Inter],
            step: None,
        },
        text: Style {
            list: &[FontId::Noto, FontId::SystemJa],
            step: None,
        },
        pill: Style {
            list: &[FontId::Inter, FontId::Noto, FontId::SystemJa],
            step: None,
        },
        gap: Some(-2.5),
        dots: false,
    },
    Look {
        digits: Style {
            list: &[FontId::DotGothic],
            step: Some(16.0),
        },
        text: Style {
            list: &[FontId::Misaki, FontId::SystemJa],
            step: Some(8.0),
        },
        pill: Style {
            list: &[FontId::Misaki, FontId::SystemJa],
            step: Some(8.0),
        },
        gap: None,
        dots: true,
    },
];

/// The outline of a letter: in a font read here, or already in pixels (y down from the baseline) with its ink
/// (left, bottom, right, top; up from the baseline).
enum Path {
    Font(&'static Font, GlyphId),
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Ready(Segments, Option<(f32, f32, f32, f32)>),
}

/// Lines (1), quadratic (2) and cubic (3) curves, each with its points.
type Segments = Vec<(u8, [(f32, f32); 4])>;

struct Glyph {
    shape: Path,
    /// From where the line starts, in pixels.
    x: f32,
    /// Up from the baseline.
    y: f32,
}

/// A line set in a font: its glyphs and its width (`measureText(...).width`, with `letterSpacing` after each letter).
struct Line {
    glyphs: Vec<Glyph>,
    width: f32,
    size: f32,
    /// Drawn as heavy as macOS draws the gothic letters (Inter, Noto Sans JP and the font of the system).
    heavy: bool,
}

/// What `measureText` gives of the ink, from the left of the line and from the alphabetic baseline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ink {
    ascent: f32,
    descent: f32,
    left: f32,
    right: f32,
}

impl Spec {
    fn primary(&self) -> Option<&'static Font> {
        self.list.iter().find_map(|&id| font(id))
    }

    fn is_misaki(&self) -> bool {
        self.list.first() == Some(&FontId::Misaki)
    }

    /// The first of the families that has `c`, as the page falls back letter by letter.
    fn font_for(&self, c: char) -> Option<&'static Font> {
        self.list
            .iter()
            .filter_map(|&id| font(id))
            .find(|f| f.shaper.glyph_index(c).is_some())
            .or_else(|| self.primary())
    }

    fn lay(&self, s: &str, gap: f32) -> Line {
        #[cfg(target_os = "macos")]
        if self.list.first() == Some(&FontId::System) {
            return system_text::lay(s, self.size, gap);
        }
        let mut glyphs = Vec::new();
        let mut pen = 0.0;
        let mut chars = s.char_indices().peekable();
        while let Some((from, c)) = chars.next() {
            let Some(f) = self.font_for(c) else { continue };
            let mut to = from + c.len_utf8();
            while let Some(&(at, next)) = chars.peek() {
                if !std::ptr::eq(self.font_for(next).unwrap_or(f), f) {
                    break;
                }
                to = at + next.len_utf8();
                chars.next();
            }
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(&s[from..to]);
            let shaped = rustybuzz::shape(&f.shaper, &[], buffer);
            let scale = self.size / f.shaper.units_per_em() as f32;
            for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                glyphs.push(Glyph {
                    shape: Path::Font(f, GlyphId(info.glyph_id as u16)),
                    x: pen + pos.x_offset as f32 * scale,
                    y: pos.y_offset as f32 * scale,
                });
                pen += pos.x_advance as f32 * scale + gap;
            }
        }
        Line {
            glyphs,
            width: pen,
            size: self.size,
            heavy: self
                .list
                .iter()
                .any(|id| matches!(id, FontId::Inter | FontId::Noto)),
        }
    }

    fn width(&self, s: &str, gap: f32) -> f32 {
        self.lay(s, gap).width
    }

    fn ink(&self, s: &str) -> Ink {
        self.lay(s, 0.0).ink()
    }

    /// How far below `y` the baseline is with `textBaseline = 'middle'`. WebKit takes the ascent and the descent of
    /// the font (hhea) in whole pixels, and half of what is between them, cut to a whole pixel.
    fn middle(&self) -> f32 {
        #[cfg(target_os = "macos")]
        if self.list.first() == Some(&FontId::System) {
            return system_text::middle(self.size);
        }
        self.primary().map_or(0.0, |f| {
            let scale = self.size / f.shaper.units_per_em() as f32;
            let (ascent, descent) = (
                js_round(f32::from(f.shaper.ascender()) * scale),
                js_round(-f32::from(f.shaper.descender()) * scale),
            );
            ((ascent - descent) / 2.0).floor()
        })
    }
}

impl Line {
    fn ink(&self) -> Ink {
        let mut ink: Option<Ink> = None;
        for g in &self.glyphs {
            let (x0, y0, x1, y1) = match &g.shape {
                Path::Font(f, id) => {
                    let Some(b) = f.shaper.glyph_bounding_box(*id) else {
                        continue;
                    };
                    let scale = self.size / f.shaper.units_per_em() as f32;
                    (
                        f32::from(b.x_min) * scale,
                        f32::from(b.y_min) * scale,
                        f32::from(b.x_max) * scale,
                        f32::from(b.y_max) * scale,
                    )
                }
                Path::Ready(_, Some(ink)) => *ink,
                Path::Ready(_, None) => continue,
            };
            let this = Ink {
                ascent: g.y + y1,
                descent: -(g.y + y0),
                left: -(g.x + x0),
                right: g.x + x1,
            };
            ink = Some(ink.map_or(this, |i| Ink {
                ascent: i.ascent.max(this.ascent),
                descent: i.descent.max(this.descent),
                left: i.left.max(this.left),
                right: i.right.max(this.right),
            }));
        }
        ink.unwrap_or_default()
    }
}

/// Collects an outline in pixels, to be filled.
struct Outline {
    scale: f32,
    x: f32,
    y: f32,
    lines: Vec<[(f32, f32); 4]>,
    kinds: Vec<u8>,
    start: (f32, f32),
    at: (f32, f32),
}

impl Outline {
    fn to(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
    fn push(&mut self, kind: u8, points: [(f32, f32); 4]) {
        self.kinds.push(kind);
        self.lines.push(points);
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.to(x, y);
        self.at = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.to(x, y);
        self.push(1, [self.at, p, p, p]);
        self.at = p;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.to(x1, y1), self.to(x, y));
        self.push(2, [self.at, c, p, p]);
        self.at = p;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1, c2, p) = (self.to(x1, y1), self.to(x2, y2), self.to(x, y));
        self.push(3, [self.at, c1, c2, p]);
        self.at = p;
    }
    fn close(&mut self) {
        if self.at != self.start {
            self.push(1, [self.at, self.start, self.start, self.start]);
        }
        self.at = self.start;
    }
}

impl Canvas {
    /// `fillText` of a line whose left is `x`, on the baseline `baseline`.
    fn line(&mut self, line: &Line, x: f32, baseline: f32, color: Rgb) {
        for g in &line.glyphs {
            let (ox, oy) = (x + g.x, baseline - g.y);
            let mut o = Outline {
                scale: 1.0,
                x: ox,
                y: oy,
                lines: Vec::new(),
                kinds: Vec::new(),
                start: (0.0, 0.0),
                at: (0.0, 0.0),
            };
            match &g.shape {
                Path::Font(f, id) => {
                    o.scale = line.size / f.shaper.units_per_em() as f32;
                    if f.shaper.outline_glyph(*id, &mut o).is_none() {
                        continue;
                    }
                }
                Path::Ready(segments, _) => {
                    for (kind, q) in segments {
                        o.push(*kind, q.map(|(px, py)| (ox + px, oy + py)));
                    }
                }
            }
            if o.lines.is_empty() {
                continue;
            }
            let all = o.lines.iter().flatten();
            let (x0, y0) = all
                .clone()
                .fold((f32::MAX, f32::MAX), |(a, b), p| (a.min(p.0), b.min(p.1)));
            let (x1, y1) = all.fold((f32::MIN, f32::MIN), |(a, b), p| (a.max(p.0), b.max(p.1)));
            let (left, top) = (x0.floor(), y0.floor());
            let (left, top) = (left - 1.0, top - 1.0);
            let (w, h) = (
                (x1.ceil() - left) as usize + 2,
                (y1.ceil() - top) as usize + 2,
            );
            let (spread, curve) = if line.heavy { heavy() } else { (0.0, 1.0) };
            let shifts: &[(f32, f32)] = if spread > 0.0 {
                &[(0.0, 0.0), (-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]
            } else {
                &[(0.0, 0.0)]
            };
            let mut cover = vec![0f32; w * h];
            for (sx, sy) in shifts {
                let mut r = ab_glyph_rasterizer::Rasterizer::new(w, h);
                let p = |q: (f32, f32)| {
                    ab_glyph_rasterizer::point(q.0 - left + sx * spread, q.1 - top + sy * spread)
                };
                for (kind, q) in o.kinds.iter().zip(&o.lines) {
                    match kind {
                        1 => r.draw_line(p(q[0]), p(q[1])),
                        2 => r.draw_quad(p(q[0]), p(q[1]), p(q[2])),
                        _ => r.draw_cubic(p(q[0]), p(q[1]), p(q[2]), p(q[3])),
                    }
                }
                r.for_each_pixel_2d(|i, j, a| {
                    let c = &mut cover[j as usize * w + i as usize];
                    *c = c.max(a.clamp(0.0, 1.0));
                });
            }
            for (n, a) in cover.into_iter().enumerate() {
                let a = 1.0 - (1.0 - a).powf(curve);
                self.blend(
                    left as i32 + (n % w) as i32,
                    top as i32 + (n / w) as i32,
                    color,
                    a,
                );
            }
        }
    }
}

/// How much heavier the gothic letters are drawn: (how far the outline is spread, in pixels; the curve of the
/// cover). With these the ink of the gothic letters is 0.98 to 1.02 of that in the picture of WKWebView
/// (tools/lcd-compare, 2026-12-21).
fn heavy() -> (f32, f32) {
    (0.2, 1.5)
}

// ---------- the drawing, as src/js/lcd-draw.js ----------

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

/// Letters drawn again, as dots: in the small font the 0 looks like an 8, and the wide letters are filled in.
fn redrawn_rows(c: char) -> Option<&'static [&'static str]> {
    Some(match c {
        '0' => &[".#.", "#.#", "#.#", "#.#", "#.#", "#.#", ".#."],
        'M' => &[
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
        'N' => &["#..#", "##.#", "##.#", "#.##", "#.##", "#..#", "#..#"],
        'W' => &[
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#",
        ],
        'm' => &["####.", "#.#.#", "#.#.#", "#.#.#", "#.#.#"],
        'w' => &["#...#", "#...#", "#.#.#", "#.#.#", ".#.#."],
        _ => return None,
    })
}

/// The icons made of dots: 12 rows of 12; `o` is in the accent colour.
fn dot_icon(icon: Icon) -> [&'static str; 12] {
    match icon {
        Icon::Laptop => [
            "............",
            ".##########.",
            ".#oooooooo#.",
            ".#........#.",
            ".#........#.",
            ".#........#.",
            ".#........#.",
            ".##########.",
            "............",
            "############",
            "............",
            "............",
        ],
        Icon::Monitor => [
            "############",
            "#oooooooooo#",
            "#..........#",
            "#..........#",
            "#..........#",
            "#..........#",
            "############",
            ".....##.....",
            ".....##.....",
            "...######...",
            "............",
            "............",
        ],
        Icon::Music => [
            "............",
            "...#######..",
            "...#.....#..",
            "...#######..",
            "...#.....#..",
            "...#.....#..",
            "...#.....#..",
            ".###..####..",
            "#..#.#...#..",
            "#..#.#...#..",
            ".##...###...",
            "............",
        ],
    }
}

/// The distance from `p` to the segment from `a` to `b`.
fn to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// The distance from `p` to the arc around `c` of radius `r`, clockwise from `from` to `to` (as `ctx.arc`).
fn to_arc(p: (f32, f32), c: (f32, f32), r: f32, from: f32, to: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let angle = (p.1 - c.1).atan2(p.0 - c.0);
    if (angle - from).rem_euclid(tau) <= (to - from).rem_euclid(tau) {
        return ((p.0 - c.0).hypot(p.1 - c.1) - r).abs();
    }
    let end = |a: f32| (c.0 + r * a.cos(), c.1 + r * a.sin());
    let (a, b) = (end(from), end(to));
    (p.0 - a.0)
        .hypot(p.1 - a.1)
        .min((p.0 - b.0).hypot(p.1 - b.1))
}

struct Painter<'c> {
    c: &'c mut Canvas,
    look: &'static Look,
}

impl Painter<'_> {
    fn big(&self, n: f32) -> Spec {
        self.look.digits.at(n)
    }
    fn small(&self, n: f32) -> Spec {
        self.look.text.at(n)
    }
    fn pill(&self, n: f32) -> Spec {
        self.look.pill.at(n)
    }
    fn gap_of(&self, usual: f32) -> f32 {
        self.look.gap.unwrap_or(usual)
    }

    /// How large the dots of the small font are: it is used in two sizes. 0 for any other.
    fn small_dot(&self, spec: Spec) -> f32 {
        if self.look.dots && spec.is_misaki() {
            spec.size / 8.0
        } else {
            0.0
        }
    }
    fn redrawn(&self, spec: Spec, c: char) -> Option<&'static [&'static str]> {
        if self.small_dot(spec) > 0.0 {
            redrawn_rows(c)
        } else {
            None
        }
    }

    fn letter(&mut self, spec: Spec, c: char, x: f32, baseline: f32, color: Rgb) {
        let mut buf = [0u8; 4];
        let Some(rows) = self.redrawn(spec, c) else {
            let line = spec.lay(c.encode_utf8(&mut buf), 0.0);
            return self.c.line(&line, x, baseline, color);
        };
        let side = self.small_dot(spec);
        let top = baseline + js_round(spec.ink("H").descent) - rows.len() as f32 * side;
        for (j, row) in rows.iter().enumerate() {
            for (i, dot) in row.chars().enumerate() {
                if dot == '#' {
                    self.c.rect(
                        x + i as f32 * side,
                        top + j as f32 * side,
                        side,
                        side,
                        color,
                    );
                }
            }
        }
    }

    /// The left and right edges of a letter, as the page measures them (`shape` of lcd-draw.js). WebKit gives no
    /// edges of the ink there, only 0 and the advance; Chromium (and so WebView2) gives those of the ink.
    fn shape(&self, spec: Spec, c: char) -> (f32, f32) {
        let mut buf = [0u8; 4];
        (0.0, js_round(spec.width(c.encode_utf8(&mut buf), 0.0)))
    }

    /// Where each letter made of dots goes, and the width of all.
    fn set_dots(&self, spec: Spec, s: &str, dot: f32, gap: f32) -> (Vec<(char, f32)>, f32) {
        let mut places = Vec::new();
        let mut buf = [0u8; 4];
        if self.small_dot(spec) == 2.0 {
            const CELL: f32 = 10.0;
            let mut cell = 0.0;
            for c in s.replace(" (", "(").chars() {
                let w = spec.width(c.encode_utf8(&mut buf), 0.0);
                let cells = if w > 12.0 { 2.0 } else { 1.0 };
                let five = self.redrawn(spec, c).is_some_and(|rows| rows[0].len() == 5);
                if c != ' ' {
                    places.push((
                        c,
                        cell * CELL
                            + if cells == 2.0 {
                                (2.0 * CELL - w) / 2.0 - 1.0
                            } else if five {
                                -2.0
                            } else {
                                0.0
                            },
                    ));
                }
                cell += cells;
            }
            return (places, cell * CELL - 4.0);
        }
        let (mut at, mut last, mut shaped) = (0.0, 0.0, false);
        for c in s.chars() {
            if c.is_ascii_alphabetic() || matches!(c, '!' | '\'' | '’') {
                let (left, right) = self.shape(spec, c);
                let mine = self.redrawn(spec, c);
                let ink = mine.map_or(right - left, |rows| {
                    rows[0].len() as f32 * self.small_dot(spec)
                });
                places.push((c, if mine.is_some() { at } else { at - left }));
                at += ink;
                last = at;
                at += 2.0 * dot;
                shaped = true;
            } else {
                if shaped {
                    at -= dot;
                }
                places.push((c, at));
                at += spec.width(c.encode_utf8(&mut buf), 0.0);
                last = at;
                at += gap;
                shaped = false;
            }
        }
        (places, last)
    }

    // As `text` of lcd-draw.js, with the same arguments.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        spec: Spec,
        align: Align,
        color: Rgb,
        gap: f32,
    ) -> f32 {
        if self.look.dots {
            let (places, w) = self.set_dots(spec, s, 1.0, 1.0);
            let down = js_round(y + spec.middle());
            let left = js_round(match align {
                Align::Center => x - w / 2.0,
                Align::Right => x - w,
                Align::Left => x,
            });
            for (c, at) in places {
                self.letter_in(spec, c, left + js_round(at), down, color);
            }
            return w;
        }
        let line = spec.lay(s, gap);
        let w = line.width;
        let left = match align {
            Align::Center => x - (w - gap) / 2.0,
            Align::Right => x - w,
            Align::Left => x,
        };
        self.c.line(&line, left, y + spec.middle(), color);
        w
    }

    fn letter_in(&mut self, spec: Spec, c: char, x: f32, baseline: f32, color: Rgb) {
        self.letter(spec, c, x, baseline, color)
    }

    /// A time in the big digits, with its colon raised to the middle of them.
    fn digital(&mut self, s: &str, x: f32, y: f32, spec: Spec, align: Align, gap: f32) {
        let middle = |c: &str| {
            let ink = spec.ink(c);
            (ink.descent - ink.ascent) / 2.0
        };
        let raise = middle("0") - middle(":");
        let mut parts = Vec::new();
        for (i, part) in s.split(':').enumerate() {
            if i > 0 {
                parts.push(":");
            }
            parts.push(part);
        }
        let widths: Vec<f32> = parts.iter().map(|p| spec.width(p, gap)).collect();
        let mut at = if align == Align::Center {
            x - (widths.iter().sum::<f32>() - gap) / 2.0
        } else {
            x
        };
        for (part, w) in parts.iter().zip(widths) {
            self.text(
                part,
                at,
                if *part == ":" { y + raise } else { y },
                spec,
                Align::Left,
                WHITE,
                gap,
            );
            at += w;
        }
    }

    fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32) {
        if self.look.dots {
            let dot = js_round(size / 12.0);
            for (j, row) in dot_icon(icon).iter().enumerate() {
                for (i, c) in row.chars().enumerate() {
                    if c != '.' {
                        let color = if c == 'o' { ACCENT } else { WHITE };
                        self.c.rect(
                            js_round(x) + i as f32 * dot,
                            js_round(y) + j as f32 * dot,
                            dot,
                            dot,
                            color,
                        );
                    }
                }
            }
            return;
        }
        // Only the note is drawn in lines (ICONS.music): a stem and a beam, and two rings, 2 wide with round ends.
        let k = size / 24.0;
        let at = |p: (f32, f32)| (x + p.0 * k, y + p.1 * k);
        let stems = [(9.0, 18.0), (9.0, 5.0), (21.0, 3.0), (21.0, 16.0)].map(at);
        let rings = [((6.0, 18.0), 3.0), ((18.0, 16.0), 3.0)].map(|(c, r)| (at(c), r * k));
        let half = k;
        self.c.shade((x, y, x + size, y + size), WHITE, |px, py| {
            let p = (px, py);
            let lines = stems
                .windows(2)
                .map(|w| to_segment(p, w[0], w[1]))
                .fold(f32::MAX, f32::min);
            let rings = rings
                .iter()
                .map(|(c, r)| ((p.0 - c.0).hypot(p.1 - c.1) - r).abs())
                .fold(f32::MAX, f32::min);
            half - lines.min(rings) + 0.5
        });
    }

    fn pill_width(&self, s: &str, spec: Spec) -> f32 {
        if self.look.dots {
            self.set_dots(spec, s, 1.0, 1.0).1
        } else {
            spec.width(s, 0.0)
        }
    }

    /// A name on the strip whose top is `y`.
    /// `end`: how much is taken at its right end.
    fn name_pill(&mut self, label: &Label<'_>, y: f32, end: f32) {
        let used = self.look;
        let (mut image, mut mark) = (label.image, label.mark);
        if self.look.dots
            && let Some(dots) = label.dots
        {
            image = None;
            mark = Some(dots);
        }
        if label.plain && !self.look.dots {
            self.look = &LOOKS[0];
        }
        let before = image.is_some() || mark.is_some();
        let room = if before {
            if self.look.dots { 200.0 } else { 208.0 }
        } else {
            228.0
        } - end;
        let spec = if before || self.pill_width(&label.name, self.pill(17.0)) <= room {
            self.pill(17.0)
        } else {
            self.pill(16.0)
        };
        let text = self.cut(&label.name, spec, room);
        self.c.rect(0.0, y, SIDE, STRIP, BLACK);
        if let Some(image) = image {
            self.c.image(
                image,
                4,
                (y + (STRIP - ICON) / 2.0) as i32,
                ICON as u32,
                false,
            );
        }
        if let Some(mark) = mark {
            if self.look.dots {
                self.icon(mark, 4.0, y, DOT_ICON);
            } else {
                self.icon(mark, 4.0, y + (STRIP - ICON) / 2.0, ICON);
            }
        }
        let x = if before {
            if self.look.dots { 34.0 } else { 28.0 }
        } else {
            6.0
        };
        self.text(&text, x, y + ON_STRIP, spec, Align::Left, WHITE, 0.0);
        self.look = used;
    }

    /// The name, cut with "…" to fit `room`, as the page cuts it: the most letters that fit before the "…".
    /// Found by halving, on no more letters than could ever fit: a long name is not laid out once a letter.
    fn cut(&self, name: &str, spec: Spec, room: f32) -> String {
        let letters: Vec<char> = name.chars().take(MOST_ON_STRIP + 1).collect();
        if letters.len() <= MOST_ON_STRIP && self.pill_width(name, spec) <= room {
            return name.to_string();
        }
        let with = |k: usize| letters[..k].iter().chain(['…'].iter()).collect::<String>();
        let (mut fits, mut not) = (0, letters.len());
        while not - fits > 1 {
            let k = (fits + not) / 2;
            if self.pill_width(&with(k), spec) <= room {
                fits = k;
            } else {
                not = k;
            }
        }
        with(fits)
    }

    fn date_pill(&mut self, s: &Screen<'_>, y: f32) {
        self.c.rect(0.0, y, SIDE, STRIP, BLACK);
        let spec = self.pill(17.0);
        self.text(
            &date(&s.now, s.english),
            6.0,
            y + ON_STRIP,
            spec,
            Align::Left,
            WHITE,
            0.0,
        );
        self.text(
            &in_words(self.now_on(s)),
            234.0,
            y + ON_STRIP,
            spec,
            Align::Right,
            WHITE,
            0.0,
        );
    }

    /// The knob, with the part of its turn that is in use lit. The line stops short of the arcs, or it
    /// looks like the hand of a gauge.
    fn knob(&mut self, knob: Knob) {
        let (cx, cy) = (KNOB_LEFT + ICON / 2.0, STRIP / 2.0);
        let turn = |side: Preset| match side {
            Preset::Left => -1.0,
            Preset::Top => 0.0,
            Preset::Right => 1.0,
        };
        let around = (cx - 10.0, cy - 10.0, cx + 10.0, cy + 10.0);
        for side in [Preset::Left, Preset::Top, Preset::Right] {
            let (middle, half) = (
                105.0_f32 * turn(side),
                if side == Preset::Top { 52.0_f32 } else { 37.0 },
            );
            let color = if side == knob.used { WHITE } else { UNLIT };
            self.c.shade(around, color, |x, y| {
                let (dx, dy) = (x - cx, y - cy);
                let angle = dx.atan2(-dy).to_degrees();
                let off = (angle - middle).clamp(-half, half) + middle;
                let (sin, cos) = off.to_radians().sin_cos();
                0.9 + 0.5 - (dx - 8.0 * sin).hypot(dy + 8.0 * cos)
            });
        }
        self.c
            .shade(around, KNOB_FACE, |x, y| 5.5 - (x - cx).hypot(y - cy));
        let (sin, cos) = (142.0_f32 * turn(knob.at)).to_radians().sin_cos();
        self.c.shade(around, WHITE, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let along = (dx * sin - dy * cos).clamp(0.0, 2.8);
            1.1 + 0.5 - (dx - along * sin).hypot(dy + along * cos)
        });
    }

    /// Made of dots, 午前 and 午後 are hard to read: AM and PM are used with either date.
    fn now_on(&self, s: &Screen<'_>) -> (&'static str, String) {
        clock(
            s.now.hour,
            s.now.minute,
            s.half,
            s.english || self.look.dots,
        )
    }

    /// The big time, with 午前 or 午後 before it; smaller when the two would not fit.
    fn big_time(&mut self, (half, time): (&str, String), y: f32, k: f32) {
        let digits = |p: &Self, n: f32| p.big(66.0 * n);
        if half.is_empty() {
            let (spec, gap) = (digits(self, k), self.gap_of(3.3) * k);
            return self.digital(&time, 120.0, y, spec, Align::Center, gap);
        }
        let wide = |p: &Self, n: f32| digits(p, n).width(&time, p.gap_of(2.0) * n);
        let n = k.min(k * 224.0 / (wide(self, k) + 46.0 * k));
        let w = wide(self, n);
        let x = 120.0 - (w + 46.0 * n) / 2.0;
        let spec = self.small(20.0 * n);
        self.text(half, x, y + 13.0 * n, spec, Align::Left, WHITE, 0.0);
        let (spec, gap) = (digits(self, n), self.gap_of(2.0) * n);
        self.digital(&time, x + 46.0 * n, y, spec, Align::Left, gap);
    }

    /// The date in Japanese, with the day of the week 2px smaller, and little room before its brackets.
    fn day_line(&mut self, s: &str, y: f32, k: f32) {
        let (size, gap) = (22.0 * k, 2.0 * k);
        let (day, rest) = s.split_once(' ').unwrap_or((s, ""));
        let inner = rest
            .strip_prefix('(')
            .and_then(|r| r.strip_suffix(')'))
            .unwrap_or(rest);
        let parts = [day, "(", inner, ")"];
        let room = [4.0 * k, -2.0, -2.0, 0.0];
        let specs: Vec<Spec> = (0..4)
            .map(|i| {
                self.small(if i == 2 && !self.look.dots {
                    size - 2.0
                } else {
                    size
                })
            })
            .collect();
        let widths: Vec<f32> = parts
            .iter()
            .zip(&specs)
            .zip(room)
            .map(|((p, f), r)| f.width(p, gap) + r)
            .collect();
        let mut at = 120.0 - (widths.iter().sum::<f32>() - gap) / 2.0;
        for i in 0..4 {
            self.text(parts[i], at, y, specs[i], Align::Left, WHITE, gap);
            at += widths[i];
        }
    }

    fn clock(&mut self, s: &Screen<'_>, y: f32, h: f32) {
        let k = if h > 200.0 {
            1.28
        } else if h > 160.0 {
            1.14
        } else {
            1.0
        };
        if s.english {
            let spec = self.big(26.0 * k);
            self.text(
                &date(&s.now, true),
                120.0,
                y - 35.0 * k,
                spec,
                Align::Center,
                WHITE,
                2.0 * k,
            );
        } else {
            self.day_line(&date(&s.now, false), y - 35.0 * k, k);
        }
        let now = self.now_on(s);
        self.big_time(now, y + 21.0 * k, k);
    }

    fn calendar(&mut self, s: &Screen<'_>, y: f32, h: f32) {
        let rows = weeks(&s.now, s.start);
        let head = h > 200.0;
        let row = 30f32.min((h - if head { 54.0 } else { 6.0 }) / (rows.len() as f32 + 1.0));
        let size = 18f32.min(js_round(row * 0.7));
        let mut at = y - ((rows.len() as f32 + 1.0) * row + if head { 40.0 } else { 0.0 }) / 2.0;
        if head {
            let spec = self.small(if self.look.dots { 32.0 } else { 38.0 });
            self.text(
                &s.now.month.to_string(),
                16.0,
                at + 16.0,
                spec,
                Align::Left,
                WHITE,
                -3.0,
            );
            let spec = self.small(17.0);
            self.text(
                &s.now.year.to_string(),
                222.0,
                at + 23.0,
                spec,
                Align::Right,
                DIM,
                0.0,
            );
            at += 40.0;
        }
        let x = |i: usize| 27.0 + i as f32 * 31.0;
        let sunday = (7 - s.start) % 7;
        let head_spec = self.small(size * if s.week { 0.95 } else { 0.86 });
        for i in 0..7 {
            let day = (i + s.start) % 7;
            let name = if s.week {
                &WEEK_EN[day][..1]
            } else {
                WEEK[day]
            };
            self.text(
                name,
                x(i),
                at + row / 2.0,
                head_spec,
                Align::Center,
                DIM,
                0.0,
            );
        }
        let spec = self.small(size);
        for (r, days) in rows.iter().enumerate() {
            for (i, &n) in days.iter().enumerate() {
                if n == 0 {
                    continue;
                }
                let cy = at + row * (r as f32 + 1.5);
                let today = n == s.now.day;
                if today {
                    self.c.round_rect(
                        x(i) - 14.5,
                        cy - row / 2.0,
                        29.0,
                        row,
                        if self.look.dots { 0.0 } else { 8.0 },
                        WHITE,
                    );
                }
                let color = if today {
                    BLACK
                } else if i == sunday {
                    DIM
                } else {
                    WHITE
                };
                self.text(
                    &n.to_string(),
                    x(i),
                    cy + 0.5,
                    spec,
                    Align::Center,
                    color,
                    0.0,
                );
            }
        }
    }

    /// The middle of a picture, as large as `square` gives.
    fn fill(&mut self, image: Option<&RgbaImage>, s: &Screen<'_>) {
        let Some(image) = image else { return };
        let (left, top, side) = square(s);
        self.c
            .image(image, left as i32, top as i32, side as u32, true);
    }

    /// In place of a cover, while nothing plays or when the song has none: a record.
    fn record(&mut self, s: &Screen<'_>) {
        let (left, top, side) = square(s);
        let k = side / SIDE;
        let at = |p: f32| p * k;
        let c = (left + at(120.0), top + at(120.0));
        let bounds = (left, top, left + side, top + side);
        self.c.rect(left, top, side, side, [0x8C, 0x8A, 0x87]);
        let disc = |canvas: &mut Canvas, r: f32, color: Rgb| {
            canvas.shade(bounds, color, |x, y| at(r) - (x - c.0).hypot(y - c.1) + 0.5)
        };
        disc(self.c, 100.0, [0x1E, 0x1A, 0x19]);
        for r in [86.0, 72.0, 58.0] {
            for from in [-0.35, std::f32::consts::PI - 0.35] {
                self.c.shade(bounds, [0x6A, 0x5D, 0x57], |x, y| {
                    at(1.5) - to_arc((x, y), c, at(r), from - 0.9, from + 0.1) + 0.5
                });
            }
        }
        disc(self.c, 42.0, [0xF2, 0x60, 0x1F]);
        disc(self.c, 7.0, [0x1E, 0x1A, 0x19]);
    }

    fn dot_font(&self, size: f32) -> Spec {
        if size < 64.0 {
            self.pill(size)
        } else {
            self.big(size)
        }
    }

    /// How tall the digits are.
    fn tall(&self, size: f32) -> f32 {
        js_round(self.dot_font(size).ink("0").ascent)
    }

    /// Writes `s` with the top of its digits at `top`. Returns the width.
    fn dots(&mut self, s: &str, x: f32, top: f32, size: f32, center: bool, gap: f32) -> f32 {
        let spec = self.dot_font(size);
        let (places, w) = self.set_dots(spec, s, size / 16.0, gap);
        let left = js_round(if center { x - w / 2.0 } else { x });
        let down = js_round(top + self.tall(size));
        for (c, at) in places {
            self.letter(spec, c, left + js_round(at), down, WHITE);
        }
        w
    }

    /// The time, with little room around its colon, and a smaller AM or PM before it.
    fn dot_time(&mut self, (half, time): (&str, String), top: f32) {
        let (size, dot, colon) = (64.0, 4.0, 6.0);
        let between = 8.0 * dot + dot;
        let high = self.tall(size);
        let (h, m) = time.split_once(':').unwrap_or((&time, ""));
        let spec = self.big(size);
        let wide = |part: &str| spec.width(part, 0.0) + (part.chars().count() as f32 - 1.0) * dot;
        let (a, b) = (wide(h), wide(m));
        let before = if half.is_empty() { 0.0 } else { 44.0 };
        // A 1 has much room at its left.
        let mut x = js_round(120.0 - (a + dot + between + b + before) / 2.0)
            - if half.is_empty() && h.starts_with('1') {
                dot
            } else {
                0.0
            };
        if !half.is_empty() {
            // Always where they are with two digits before the colon, so that nothing moves from 9:59 to 10:00.
            let left = js_round(120.0 - (2.0 * b + dot + between + before) / 2.0);
            let small_top = top + high - self.tall(32.0);
            self.dots(half, left, small_top, 32.0, false, 2.0);
            x = left + before + b - a;
        }
        self.dots(h, x, top, size, false, size / 16.0);
        // The colon of the font is twice as heavy as its digits.
        let down = js_round(high * 0.27);
        for y in [top + down, top + high - down - colon] {
            self.c.rect(
                js_round(x + a + (between + dot - colon) / 2.0),
                y,
                colon,
                colon,
                WHITE,
            );
        }
        self.dots(m, x + a + dot + between, top, size, false, size / 16.0);
    }

    fn dot_clock(&mut self, s: &Screen<'_>, y: f32, h: f32) {
        let line = self.tall(16.0);
        let room = if h > 160.0 { 34.0 } else { 26.0 };
        let top = js_round(y - (line + room + self.tall(64.0)) / 2.0);
        self.dots(&date(&s.now, s.english), 120.0, top, 16.0, true, 2.0);
        let now = self.now_on(s);
        self.dot_time(now, top + line + room);
    }
}

/// Where a picture goes: (left, top, side). The whole screen, which the strips then cover in part, or the square between them.
fn square(s: &Screen<'_>) -> (f32, f32, f32) {
    if s.full {
        return (0.0, 0.0, SIDE);
    }
    let top = if s.profile.is_some() { STRIP } else { 0.0 };
    let side = if s.foot.is_some() { BELOW } else { SIDE } - top;
    ((SIDE - side) / 2.0, top, side)
}

/// The picture for `state`, as `draw` of src/js/lcd-draw.js makes it.
pub fn draw(state: &Screen<'_>) -> Canvas {
    let mut canvas = Canvas::new();
    let mut p = Painter {
        c: &mut canvas,
        look: LOOKS.get(state.face).unwrap_or(&LOOKS[0]),
    };
    let top = if state.profile.is_some() {
        STRIP + 6.0
    } else {
        0.0
    };
    let bottom = if state.foot.is_some() {
        BELOW - 6.0
    } else {
        SIDE
    };
    let (y, h) = ((top + bottom) / 2.0, bottom - top);
    match state.main {
        Some(Main::Clock) if p.look.dots => p.dot_clock(state, y, h),
        Some(Main::Clock) => p.clock(state, y, h),
        Some(Main::Calendar) => p.calendar(state, y, h),
        Some(Main::Picture) => p.fill(state.image, state),
        Some(Main::Jacket) if state.cover.is_some() => p.fill(state.cover, state),
        Some(Main::Jacket) => p.record(state),
        None => {}
    }
    let knob = state.knob.filter(|_| state.profile.is_some());
    let end = if knob.is_some() {
        SIDE - KNOB_LEFT
    } else {
        0.0
    };
    if state.top_date {
        p.date_pill(state, 0.0);
    } else if let Some(profile) = &state.profile {
        p.name_pill(profile, 0.0, end);
    }
    if let Some(knob) = knob {
        p.knob(knob);
    }
    match state.foot {
        Some(Foot::Song) => {
            if let Some(below) = &state.below {
                p.name_pill(below, BELOW, 0.0);
            }
        }
        Some(Foot::Clock) => p.date_pill(state, BELOW),
        None => {}
    }
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Moment {
        Moment {
            year,
            month,
            day,
            hour,
            minute,
        }
    }

    fn of(settings: Settings) -> Canvas {
        draw(&screen(
            &settings,
            at(2026, 12, 21, 9, 5),
            None,
            None,
            None,
            None,
        ))
    }

    fn lit(c: &Canvas, x0: usize, y0: usize, x1: usize, y1: usize) -> usize {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| c.px[y * SIZE + x] != BLACK)
            .count()
    }

    #[test]
    fn the_bundled_fonts_load() {
        for id in [
            FontId::Fredoka,
            FontId::Rounded,
            FontId::Inter,
            FontId::Noto,
            FontId::DotGothic,
            FontId::Misaki,
        ] {
            assert!(font(id).is_some(), "{id:?}");
        }
    }

    #[test]
    fn off_and_nothing_chosen_are_black() {
        let off = of(Settings {
            main: Some(Main::Clock),
            top: Some(Top::Date),
            off: true,
            ..Settings::default()
        });
        assert!(off.px.iter().all(|&p| p == BLACK));
        assert!(of(Settings::default()).px.iter().all(|&p| p == BLACK));
        assert_eq!(off.rgb565().len(), SIZE * SIZE * 2);
    }

    /// The "0" of the dot face is drawn by hand: on the white box of today it is black too (10, 20 and 30).
    #[test]
    fn the_hand_drawn_zero_of_today_is_seen() {
        let c = draw(&screen(
            &Settings {
                face: 2,
                main: Some(Main::Calendar),
                ..Settings::default()
            },
            at(2026, 12, 20, 9, 5),
            None,
            None,
            None,
            None,
        ));
        // The box of today: the only place, below the month, with blocks of white.
        let block: Vec<(usize, usize)> = (60..SIZE - 6)
            .flat_map(|y| (0..SIZE - 6).map(move |x| (x, y)))
            .filter(|&(x, y)| (0..6).all(|j| (0..6).all(|i| c.px[(y + j) * SIZE + x + i] == WHITE)))
            .collect();
        assert!(!block.is_empty(), "today has its box");
        let (x0, y0) = block
            .iter()
            .fold((SIZE, SIZE), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let (x1, y1) = block
            .iter()
            .fold((0, 0), |a, p| (a.0.max(p.0 + 6), a.1.max(p.1 + 6)));
        let mid = (x0 + x1) / 2;
        let dark = |a: usize, b: usize| {
            (y0..=y1)
                .flat_map(|y| (a..b).map(move |x| (x, y)))
                .filter(|&(x, y)| c.px[y * SIZE + x] == BLACK)
                .count()
        };
        let (two, zero) = (dark(x0, mid), dark(mid, x1));
        // Without the black "0" only the end of the "2" is dark on the right: about a quarter of the left.
        assert!(two > 0 && zero * 2 > two, "the 0 is seen: {two} {zero}");
    }

    #[test]
    fn a_very_long_name_is_cut_at_once() {
        let long = "あ".repeat(5000) + &"W".repeat(5000);
        let mut canvas = Canvas::new();
        let p = Painter {
            c: &mut canvas,
            look: &LOOKS[0],
        };
        let spec = p.pill(17.0);
        let started = std::time::Instant::now();
        let cut = p.cut(&long, spec, 208.0);
        assert!(
            started.elapsed().as_secs_f32() < 1.0,
            "{:?}",
            started.elapsed()
        );
        assert!(cut.ends_with('…') && p.pill_width(&cut, spec) <= 208.0);
        let one_more: String = long
            .chars()
            .take(cut.chars().count())
            .chain(['…'])
            .collect();
        assert!(p.pill_width(&one_more, spec) > 208.0, "the most that fit");
        assert_eq!(p.cut("Photoshop", spec, 208.0), "Photoshop");
    }

    #[test]
    fn the_days_of_the_month() {
        let d = at(2026, 12, 21, 0, 0);
        assert_eq!(d.weekday(), 1, "a Monday");
        let w = weeks(&d, 0);
        assert_eq!(w[0], [0, 0, 1, 2, 3, 4, 5], "12-01 is a Tuesday");
        assert_eq!(w.len(), 5);
        assert_eq!(weeks(&d, 1)[0], [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(at(2028, 2, 1, 0, 0).days_in_month(), 29);
        assert_eq!(date(&d, false), "12月21日 (月)");
        assert_eq!(date(&d, true), "12/21 MON");
        assert_eq!(clock(0, 5, true, false), ("午前", "0:05".to_string()));
        assert_eq!(clock(12, 5, true, false), ("午後", "0:05".to_string()));
        assert_eq!(clock(0, 5, true, true), ("AM", "12:05".to_string()));
        assert_eq!(clock(12, 5, true, true), ("PM", "12:05".to_string()));
        assert_eq!(clock(23, 5, true, false), ("午後", "11:05".to_string()));
        assert_eq!(clock(0, 5, false, false), ("", "0:05".to_string()));
        assert_eq!(clock(13, 0, true, true), ("PM", "1:00".to_string()));
        assert_eq!(clock(9, 5, false, false), ("", "9:05".to_string()));
    }

    #[test]
    fn the_date_above_is_laid_out_as_the_one_below() {
        // Date left, time right in both strips (12-21): the rows of the strip above match those below.
        let row = 4 * SIDE as usize;
        let strip = STRIP as usize * row;
        let above = of(Settings {
            top: Some(Top::Date),
            ..Settings::default()
        })
        .rgba();
        let below = of(Settings {
            foot: Some(Foot::Clock),
            ..Settings::default()
        })
        .rgba();
        let start = BELOW as usize * row;
        assert!(above[..strip] == below[start..start + strip]);
    }

    #[test]
    fn the_same_thing_is_shown_in_one_place_only() {
        let read = |v| Settings::from_json(&v);
        let s = read(serde_json::json!({"top": "date", "main": "clock", "foot": "clock"}));
        assert_eq!((s.top, s.main, s.foot), (None, Some(Main::Clock), None));
        let s = read(serde_json::json!({"top": "song", "main": "calendar", "foot": "song"}));
        assert_eq!((s.top, s.foot), (Some(Top::Song), None));
        let s = read(serde_json::json!({"top": "date", "main": "picture", "foot": "clock"}));
        assert_eq!((s.top, s.foot), (Some(Top::Date), None));
    }

    #[test]
    fn the_strips_say_what_is_set() {
        let s = screen(
            &Settings {
                top: Some(Top::Song),
                foot: Some(Foot::Song),
                ..Settings::default()
            },
            at(2026, 12, 21, 9, 5),
            None,
            None,
            None,
            Some("夜に駆ける"),
        );
        let (above, below) = (s.profile.unwrap(), s.below.unwrap());
        assert_eq!(
            (above.name.as_str(), above.plain, above.mark),
            ("夜に駆ける", true, Some(Icon::Music))
        );
        assert!(!below.name.is_empty());
        let none = screen(
            &Settings {
                top: Some(Top::Song),
                ..Settings::default()
            },
            at(2026, 12, 21, 9, 5),
            None,
            None,
            None,
            None,
        );
        // Nothing plays: the strip stays, with the note alone (12-24).
        let strip = none.profile.unwrap();
        assert_eq!((strip.name.as_str(), strip.mark), ("", Some(Icon::Music)));
        let date = screen(
            &Settings {
                top: Some(Top::Date),
                half: true,
                ..Settings::default()
            },
            at(2026, 12, 20, 22, 0),
            None,
            None,
            None,
            None,
        );
        assert_eq!(date.profile.unwrap().name, "12月20日 (日)  午後 10:00");
    }

    #[test]
    fn each_look_draws_the_clock_in_the_middle() {
        for face in 0..3 {
            let c = of(Settings {
                face,
                main: Some(Main::Clock),
                ..Settings::default()
            });
            assert!(lit(&c, 0, 0, SIZE, SIZE) > 1000, "face {face}");
            assert_eq!(
                lit(&c, 0, 0, SIZE, 20),
                0,
                "face {face}: nothing above the date"
            );
        }
    }

    #[test]
    fn the_strips_are_where_the_page_has_them() {
        let c = of(Settings {
            face: 2,
            top: Some(Top::Date),
            foot: Some(Foot::Clock),
            ..Settings::default()
        });
        assert!(lit(&c, 0, 0, SIZE, 28) > 50);
        assert!(lit(&c, 0, 212, SIZE, SIZE) > 50);
        assert_eq!(lit(&c, 0, 28, SIZE, 212), 0);
    }

    #[test]
    fn the_knob_lights_the_part_in_use_and_only_beside_the_name_of_the_app() {
        let app = || Label {
            name: "A".into(),
            ..Label::default()
        };
        let shot = |top, knob| {
            let settings = Settings {
                top,
                ..Settings::default()
            };
            let now = at_noon();
            let s = screen(&settings, now, Some(app()), None, None, Some("B"));
            draw(&s.with_knob(&settings, knob))
        };
        let turned = |at, used| shot(Some(Top::Profile), Some(Knob { at, used }));
        let lit_at = |c: &Canvas, x: usize, y: usize| c.px[y * SIZE + x][0] > 200;
        let (left, right) = (Preset::Left, Preset::Right);
        let c = turned(left, left);
        assert!(lit_at(&c, 219, 11) && !lit_at(&c, 235, 11));
        let c = turned(right, right);
        assert!(lit_at(&c, 234, 11) && !lit_at(&c, 219, 11));
        // Turned to a side that has no preset.
        let c = turned(right, Preset::Top);
        assert!(lit_at(&c, 227, 3) && !lit_at(&c, 234, 11));
        let knob = Some(Knob {
            at: left,
            used: left,
        });
        for top in [None, Some(Top::Date), Some(Top::Song)] {
            assert!(shot(top, knob).px == shot(top, None).px, "{top:?}");
        }
    }

    fn at_noon() -> Moment {
        at(2026, 12, 26, 12, 0)
    }

    #[test]
    fn a_record_without_a_cover() {
        let c = of(Settings {
            main: Some(Main::Jacket),
            full: true,
            ..Settings::default()
        });
        assert_eq!(c.px[120 * SIZE + 120], [0x1E, 0x1A, 0x19], "the hole");
        assert_eq!(c.px[120 * SIZE + 150], [0xF2, 0x60, 0x1F], "the label");
        assert_eq!(c.px[2 * SIZE + 2], [0x8C, 0x8A, 0x87], "the ground");
    }

    #[test]
    fn rgb565_is_as_the_page_makes_it() {
        let mut c = Canvas::new();
        c.px[0] = [0xF0, 0xF4, 0xFF];
        c.px[1] = [0xF2, 0x60, 0x1F];
        let out = c.rgb565();
        assert_eq!(&out[..4], &[0xF7, 0xBF, 0xF3, 0x03]);
    }

    #[test]
    fn a_picture_fills_the_square_between_the_strips() {
        let red = RgbaImage::from_pixel(300, 200, image::Rgba([255, 0, 0, 255]));
        let s = screen(
            &Settings {
                main: Some(Main::Picture),
                top: Some(Top::Date),
                foot: Some(Foot::Clock),
                ..Settings::default()
            },
            at(2026, 12, 21, 9, 5),
            None,
            Some(&red),
            None,
            None,
        );
        let c = draw(&s);
        assert_eq!(c.px[120 * SIZE + 22], [255, 0, 0]);
        assert_eq!(c.px[120 * SIZE + 21], BLACK);
        assert_eq!(c.px[120 * SIZE + 217], [255, 0, 0]);
        assert_eq!(c.px[120 * SIZE + 218], BLACK);
    }

    /// Draws the samples of tools/lcd-compare/samples.json and counts the pixels that differ from what the page drew
    /// (tools/lcd-compare/shots.py makes those first). Writes out/rust, out/diff and out/report.md there.
    #[test]
    #[ignore = "needs the shots of the page"]
    fn compare_with_the_page() {
        use serde_json::Value;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/lcd-compare");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let samples: Vec<Value> =
            serde_json::from_slice(&std::fs::read(dir.join("samples.json")).unwrap()).unwrap();
        let load = |p: &str| image::open(root.join(p)).unwrap().to_rgba8();
        let (icon, picture, cover) = (
            load("src-tauri/icons/32x32.png"),
            load("src/lcd-patty.png"),
            load("src-tauri/icons/128x128@2x.png"),
        );
        for sub in ["rust", "diff"] {
            std::fs::create_dir_all(dir.join("out").join(sub)).unwrap();
        }
        let mut report = String::from(
            "| 見本 | RGB565 で違う画素 | うち大きな差 (どれかの色で 64 以上) | うち形の差 (1px ずらしても合わない) | 参考: WKWebView と Chromium の差 |\n|---|---:|---:|---:|---:|\n",
        );
        let mut total = 0;
        for sample in &samples {
            let name = sample["name"].as_str().unwrap();
            let set = &sample["settings"];
            let settings = Settings::from_json(set);
            let n: Vec<u32> = sample["now"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect();
            let now = at(n[0] as i32, n[1], n[2], n[3], n[4]);
            let profile = sample.get("profile").map(|p| Label {
                name: p["name"].as_str().unwrap().to_string(),
                image: p["icon"].as_bool().unwrap_or(false).then_some(&icon),
                dots: (p["dots"].as_str() == Some("laptop")).then_some(Icon::Laptop),
                ..Label::default()
            });
            let state = screen(
                &settings,
                now,
                profile,
                sample["image"]
                    .as_bool()
                    .unwrap_or(false)
                    .then_some(&picture),
                sample["cover"].as_bool().unwrap_or(false).then_some(&cover),
                sample["song"].as_str(),
            );
            let mine = draw(&state);
            let page = image::open(dir.join("out/js").join(format!("{name}.png")))
                .unwrap()
                .to_rgba8();
            let other = image::open(dir.join("out/chromium").join(format!("{name}.png")))
                .ok()
                .map(|i| i.to_rgba8());
            let rgb = |p: &image::Rgba<u8>| [p[0], p[1], p[2]];
            let page_at = |x: usize, y: usize| rgb(page.get_pixel(x as u32, y as u32));
            let mine_at = |x: usize, y: usize| mine.px[y * SIZE + x];
            let far = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
            // Off by more than a pixel: no pixel around it in the other picture is near its colour.
            let alone = |x: usize,
                         y: usize,
                         of: &dyn Fn(usize, usize) -> [u8; 3],
                         other: &dyn Fn(usize, usize) -> [u8; 3]| {
                let me = of(x, y);
                let around = |d: usize, n: usize| d.saturating_sub(1)..(d + 2).min(n);
                !around(y, SIZE).any(|j| around(x, SIZE).any(|i| far(me, other(i, j)) < 64))
            };
            let to565 = |p: [u8; 3]| (p[0] >> 3, p[1] >> 2, p[2] >> 3);
            let mut sheet = RgbaImage::new(SIZE as u32 * 3, SIZE as u32);
            let (mut differ, mut big, mut shapes, mut engines) = (0, 0, 0, 0);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let (a, b) = (page_at(x, y), mine_at(x, y));
                    let d = far(a, b);
                    differ += usize::from(to565(a) != to565(b));
                    big += usize::from(d >= 64);
                    if d >= 64
                        && (alone(x, y, &mine_at, &page_at) || alone(x, y, &page_at, &mine_at))
                    {
                        shapes += 1;
                    }
                    if let Some(o) = &other {
                        engines +=
                            usize::from(to565(a) != to565(rgb(o.get_pixel(x as u32, y as u32))));
                    }
                    sheet.put_pixel(x as u32, y as u32, image::Rgba([a[0], a[1], a[2], 255]));
                    sheet.put_pixel(
                        (x + SIZE) as u32,
                        y as u32,
                        image::Rgba([b[0], b[1], b[2], 255]),
                    );
                    let shade = if d == 0 {
                        0
                    } else {
                        (64 + u16::from(d) * 3 / 4) as u8
                    };
                    sheet.put_pixel(
                        (x + 2 * SIZE) as u32,
                        y as u32,
                        image::Rgba([shade, if d >= 64 { 0 } else { shade / 2 }, 0, 255]),
                    );
                }
            }
            total += differ;
            RgbaImage::from_raw(SIZE as u32, SIZE as u32, mine.rgba())
                .unwrap()
                .save(dir.join("out/rust").join(format!("{name}.png")))
                .unwrap();
            imageops::resize(
                &sheet,
                sheet.width() * 2,
                sheet.height() * 2,
                FilterType::Nearest,
            )
            .save(dir.join("out/diff").join(format!("{name}.png")))
            .unwrap();
            report.push_str(&format!(
                "| {name} | {differ} | {big} | {shapes} | {engines} |\n"
            ));
        }
        report.push_str(&format!(
            "\n全 {} 画素 x {} 枚のうち、RGB565 で違う画素の合計 {total}\n",
            SIZE * SIZE,
            samples.len()
        ));
        std::fs::write(dir.join("out/report.md"), &report).unwrap();
        println!("{report}");
    }
}
