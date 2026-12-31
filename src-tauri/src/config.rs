//! The settings file: registered devices and the bindings of each profile.
//! Stored as JSON in the app's config folder; written atomically (temp file + rename).

use crate::i18n::t;
use crate::tf;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::keymap::{self, Modifier};
use crate::master::MasterSwitch;

pub const FORMAT: &str = "padkey-config";
pub const PROFILE_FORMAT: &str = "padkey-profiles";
pub const VERSION: u32 = 1;
pub const LABEL_MAX: usize = 40;
/// A button's display name (tap and long press).
pub const DISPLAY_NAME_MAX: usize = 20;
pub const DEVICE_NAME_MAX: usize = 16;
pub const PRESET_NAME_MAX: usize = 10;

/// One line of at most `LABEL_MAX` characters, whatever an imported file holds.
pub fn clean_account_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(LABEL_MAX)
        .collect()
}
pub const LONG_PRESS_DEFAULT_MS: u32 = 350;
pub const COMMON_PROFILE: &str = "common";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub layout: String,
    pub name: String,
    #[serde(default)]
    pub shift: i32,
    #[serde(default)]
    pub channel: Option<u8>,
    /// Optional on-screen device colour theme ID (e.g. `"orange-orange"`, `"white-white"`).
    /// Missing or unknown values fall back to the layout default in the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The unit this device is (`PortInfo::unit`), for models told apart by it (F-01). None until
    /// its first signal arrives, and always where the system does not tell units apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

impl Instance {
    /// A device of a built-in model that is not tied to a unit yet.
    pub fn new(id: &str, layout: &str, name: &str) -> Instance {
        Instance {
            id: id.into(),
            layout: layout.into(),
            name: name.into(),
            shift: 0,
            channel: None,
            color: None,
            unit: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
}

fn one() -> u8 {
    1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseAt {
    #[default]
    Point,
    Cursor,
}

/// A display as it was when a click position was recorded: where it sat on the desktop and its
/// size, in the units the pointer position is read in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouseDisplay {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn is_default_mouse_at(at: &MouseAt) -> bool {
    matches!(at, MouseAt::Point)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// A key with modifiers. `hold`: pressed while the control is held, released with it.
    Key {
        key: String,
        #[serde(default)]
        mods: Vec<Modifier>,
        #[serde(default)]
        hold: bool,
    },
    /// A menu item of the frontmost app, by its titles from the menu bar down
    /// (e.g. ["レイヤー", "新規レイヤー", "ラスターレイヤー"]).
    Menu { path: Vec<String> },
    /// A click at a recorded point on the screen or at the current cursor position.
    Mouse {
        #[serde(default, skip_serializing_if = "is_default_mouse_at")]
        at: MouseAt,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f64>,
        /// The display `x` and `y` are counted from the top-left corner of (B-03). Without it
        /// they are a point of the whole desktop.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display: Option<MouseDisplay>,
        #[serde(default)]
        button: MouseButton,
        #[serde(default = "one")]
        clicks: u8,
    },
    /// Types the text (as text input, without using the clipboard).
    Text { text: String },
    /// Opens an application, a file or a folder (a path), like double-clicking it.
    Open {
        target: String,
        /// Picked as a folder; only decides how the editor shows it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        folder: bool,
    },
    /// Opens an http or https URL in the default browser.
    Url { url: String },
    /// The system's play / pause, next or previous media key.
    Media { key: MediaKey },
    /// Shows or hides the memo window (macOS).
    Memo,
    /// Opens the window that makes a WIP picture.
    Wip,
    /// Plays one song; pressing again pauses and resumes it.
    Music {
        service: MusicService,
        #[serde(default, skip_serializing_if = "is_default_music_kind")]
        kind: MusicKind,
        /// Apple Music: persistent ID in the local library. Spotify: the ID in its link.
        id: String,
        /// Shown on the control; Apple Music also finds the song by these on another Mac.
        #[serde(default)]
        name: String,
        #[serde(default)]
        artist: String,
    },
    /// Plays a sound that comes with the app; a song stops when pressed again.
    Sound { id: String },
    /// Waits inside a sequence.
    Wait { ms: u32 },
    /// Several actions in order.
    Sequence { steps: Vec<Action> },
}

pub const MENU_DEPTH_MAX: usize = 6;
pub const TEXT_MAX: usize = 100;
pub const SEQUENCE_MAX: usize = 10;
pub const WAIT_MAX_MS: u32 = 60_000;
pub const OPEN_MAX: usize = 1024;
pub const URL_MAX: usize = 2048;
pub const MUSIC_TEXT_MAX: usize = 300;
pub const SHIFT_MIN: i32 = -127;
pub const SHIFT_MAX: i32 = 127;

/// Checks whether `target` is an absolute filesystem path (POSIX `/...`, Windows `C:\...` / `C:/...`,
/// or UNC `\\...`) without control characters, so shared profiles cannot smuggle CLI options or URL schemes.
pub fn is_absolute_target(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() || t.chars().any(|c| c.is_control()) {
        return false;
    }
    if t.starts_with('/') || t.starts_with("\\\\") {
        return true;
    }
    let bytes = t.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Validates an `Action::Url` value: only `http://` or `https://` (ASCII case-insensitive),
/// up to `URL_MAX` chars, no whitespace or control chars, non-empty host, and no `user[:pass]@`.
/// Query (`?`), ampersand (`&`), and fragment (`#`) portions are never altered.
pub fn validate_action_url(raw: &str) -> Result<(), String> {
    if raw.is_empty() {
        return Err(t("URLを入力してください").into());
    }
    if raw.chars().count() > URL_MAX {
        return Err(tf!("URLは{URL_MAX}文字までです"; URL_MAX = URL_MAX));
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(t("URLに空白や制御文字は含められません").into());
    }
    let scheme_len = if raw
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        8
    } else if raw
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
    {
        7
    } else {
        return Err(t("URLはhttp://またはhttps://で始めてください").into());
    };
    let rest = &raw[scheme_len..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err(t("URLのホスト名が空です").into());
    }
    if authority.contains('@') {
        return Err(t("URLにユーザー名やパスワードは含められません").into());
    }
    if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_open.split_once(']') else {
            return Err(t("URLのホスト名が正しくありません").into());
        };
        if ipv6.is_empty() || ipv6.contains(['[', ']']) {
            return Err(t("URLのホスト名が正しくありません").into());
        }
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return Err(t("URLのポート番号が正しくありません").into());
            };
            if port.is_empty() || port.parse::<u16>().is_err() {
                return Err(t("URLのポート番号が正しくありません").into());
            }
        }
    } else {
        let (host, port) = match authority.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        if host.is_empty() || host.contains(['[', ']', '\\', ':']) || host.chars().all(|c| c == '.')
        {
            return Err(t("URLのホスト名が正しくありません").into());
        }
        if let Some(p) = port
            && (p.is_empty() || p.parse::<u16>().is_err())
        {
            return Err(t("URLのポート番号が正しくありません").into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    /// No key of the system: the player itself is asked (macOS).
    Shuffle,
    /// As `Shuffle`: off, or all the songs.
    Repeat,
    /// The volume of the computer.
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MusicService {
    AppleMusic,
    Spotify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MusicKind {
    #[default]
    Track,
    /// Spotify only: Apple Music has no scripting command that plays an album in order.
    Album,
    Playlist,
}

fn is_default_music_kind(k: &MusicKind) -> bool {
    *k == MusicKind::Track
}

/// Validates an `Action::Music`: a library persistent ID (16 hex digits) with a title for Apple Music,
/// or an ID of 22 base62 characters for Spotify.
pub fn validate_music(
    service: MusicService,
    kind: MusicKind,
    id: &str,
    name: &str,
    artist: &str,
) -> Result<(), String> {
    if service == MusicService::AppleMusic && kind == MusicKind::Album {
        return Err(t("Apple Musicのアルバムは指定できません").into());
    }
    let id_ok = match service {
        MusicService::AppleMusic => id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        MusicService::Spotify => id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()),
    };
    if !id_ok || (service == MusicService::AppleMusic && name.trim().is_empty()) {
        return Err(t("曲を選択してください").into());
    }
    if [name, artist]
        .iter()
        .any(|s| s.chars().count() > MUSIC_TEXT_MAX || s.chars().any(char::is_control))
    {
        return Err(t("曲名かアーティスト名が正しくありません").into());
    }
    Ok(())
}

/// Checks one action. `in_sequence`: waits are only allowed inside a sequence, and sequences
/// do not nest.
pub fn validate_action(a: &Action, in_sequence: bool) -> Result<(), String> {
    match a {
        Action::Key { key, .. } => {
            if !keymap::is_known(key) {
                return Err(tf!("送信できないキーです ({key})"; key = key));
            }
        }
        Action::Menu { path } => {
            if path.is_empty() || path.len() > MENU_DEPTH_MAX {
                return Err(
                    tf!("メニューは1〜{MENU_DEPTH_MAX}段で指定してください"; MENU_DEPTH_MAX = MENU_DEPTH_MAX),
                );
            }
            if path.iter().any(|p| p.trim().is_empty()) {
                return Err(t("メニューの名前に空の段があります").into());
            }
        }
        Action::Mouse {
            at,
            x,
            y,
            display,
            clicks,
            ..
        } => {
            if let Some(d) = display {
                let fits = |v: f64| v.is_finite() && v.abs() <= 100_000.0;
                if !(fits(d.x) && fits(d.y) && fits(d.w) && fits(d.h) && d.w > 0.0 && d.h > 0.0) {
                    return Err(t("クリックする位置が正しくありません").into());
                }
                // Counted from the corner of that display, so it lies on it.
                let on = |v: &Option<f64>, size: f64| v.is_none_or(|v| v >= 0.0 && v < size);
                if *at == MouseAt::Point && !(on(x, d.w) && on(y, d.h)) {
                    return Err(t("クリックする位置が正しくありません").into());
                }
            }
            if *at == MouseAt::Point {
                match (x, y) {
                    (Some(x), Some(y))
                        if x.is_finite()
                            && y.is_finite()
                            && x.abs() <= 100_000.0
                            && y.abs() <= 100_000.0 => {}
                    _ => return Err(t("クリックする位置が正しくありません").into()),
                }
            }
            if !(1..=3).contains(clicks) {
                return Err(t("クリックの回数は1〜3回です").into());
            }
        }
        Action::Text { text } => {
            if text.is_empty() || text.chars().count() > TEXT_MAX {
                return Err(tf!("入力するテキストは1〜{TEXT_MAX}文字です"; TEXT_MAX = TEXT_MAX));
            }
        }
        Action::Open { target, .. } => {
            if target.trim().is_empty() || target.chars().count() > OPEN_MAX {
                return Err(t("開くアプリケーションかファイルを選択してください").into());
            }
            if !is_absolute_target(target) {
                return Err(t("開くアプリケーションかファイルは絶対パスで指定してください").into());
            }
        }
        Action::Url { url } => {
            validate_action_url(url)?;
        }
        Action::Memo => {
            if in_sequence {
                return Err(t("フロートメモはマクロの中では使用できません").into());
            }
        }
        Action::Wip => {
            if in_sequence {
                return Err(t("WIP画像はマクロの中では使用できません").into());
            }
        }
        Action::Media { .. } => {
            if in_sequence {
                return Err(t("曲の操作はマクロの中では使用できません").into());
            }
        }
        Action::Music {
            service,
            kind,
            id,
            name,
            artist,
        } => {
            if in_sequence {
                return Err(t("曲の再生はマクロの中では使用できません").into());
            }
            validate_music(*service, *kind, id, name, artist)?;
        }
        Action::Sound { id } => {
            if in_sequence {
                return Err(t("効果音はマクロの中では使用できません").into());
            }
            if !crate::sound::is_known(id) {
                return Err(t("この効果音はありません").into());
            }
        }
        Action::Wait { ms } => {
            if !in_sequence {
                return Err(t("待機はマクロの中だけで使用できます").into());
            }
            if *ms > WAIT_MAX_MS {
                return Err(tf!("待機は{}秒までです", WAIT_MAX_MS / 1000));
            }
        }
        Action::Sequence { steps } => {
            if in_sequence {
                return Err(t("マクロの中にマクロは設定できません").into());
            }
            if steps.is_empty() || steps.len() > SEQUENCE_MAX {
                return Err(
                    tf!("マクロのSTEPは1〜{SEQUENCE_MAX}個です"; SEQUENCE_MAX = SEQUENCE_MAX),
                );
            }
            for s in steps {
                if matches!(s, Action::Key { hold: true, .. }) {
                    return Err(
                        t("マクロの中のショートカットは「入力し続ける」にできません").into(),
                    );
                }
                validate_action(s, true)?;
            }
        }
    }
    Ok(())
}

impl Action {
    pub fn is_hold(&self) -> bool {
        matches!(self, Action::Key { hold: true, .. })
    }

    /// Whether it may run while a window of Patty is in front: it types nothing into it, and leaves it in front
    /// of other apps. Not a sequence, which can hold any step.
    pub fn runs_over_patty(&self) -> bool {
        match self {
            Action::Media { .. }
            | Action::Music { .. }
            | Action::Sound { .. }
            | Action::Memo
            | Action::Wip => true,
            Action::Key { .. }
            | Action::Menu { .. }
            | Action::Mouse { .. }
            | Action::Text { .. }
            | Action::Open { .. }
            | Action::Url { .. }
            | Action::Wait { .. }
            | Action::Sequence { .. } => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    /// Title of the tap action (shown on the control).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Icon shown above the title on buttons, keys and pads (a name from `src/js/icon-data.js`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Custom image ID (32 lowercase hex chars, stored at `<config_dir>/icons/<id>.png`) for the tap side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_image: Option<String>,
    /// Optional `#RRGGBB` background colour for the highlighted span in `label`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
    /// Highlight start index in `label` (Unicode scalar / code-point offset, inclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight_start: Option<usize>,
    /// Highlight end index in `label` (Unicode scalar / code-point offset, exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight_end: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub press: Option<Action>,
    /// The tap action as it is on screen while part of it is still to be set. It never runs: `press` is what does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub press_draft: Option<serde_json::Value>,
    /// Title of the long-press action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_label: Option<String>,
    /// Icon shown for the long-press action (a name from `src/js/icon-data.js`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_icon: Option<String>,
    /// Custom image ID for the long-press side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_icon_image: Option<String>,
    /// Optional `#RRGGBB` background colour for the highlighted span in `long_label`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_highlight: Option<String>,
    /// Highlight start index in `long_label` (Unicode scalar / code-point offset, inclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_highlight_start: Option<usize>,
    /// Highlight end index in `long_label` (Unicode scalar / code-point offset, exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_highlight_end: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_press: Option<Action>,
    /// As `press_draft`, for `long_press`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_press_draft: Option<serde_json::Value>,
}

/// The longest draft, written as JSON: ten steps with everything they were before fit.
pub const DRAFT_MAX: usize = 256 * 1024;
pub const ICON_NAME_MAX: usize = 40;

impl Binding {
    pub fn is_empty(&self) -> bool {
        let blank = |s: &Option<String>| s.as_deref().unwrap_or("").is_empty();
        blank(&self.label)
            && blank(&self.icon)
            && blank(&self.icon_image)
            && blank(&self.long_label)
            && blank(&self.long_icon)
            && blank(&self.long_icon_image)
            && self.press.is_none()
            && self.long_press.is_none()
            && self.press_draft.is_none()
            && self.long_press_draft.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Target application name or bundle/executable identifier for app-specific profiles (`None` for the common profile).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Key: `<instance id>/<control id>` or `<instance id>/<control id>:cw|ccw` for knobs.
    /// A control of a preset other than the first one has the preset after the instance: `fm1@left/btn.FX`.
    #[serde(default)]
    pub bindings: BTreeMap<String, Binding>,
    /// The presets of each device (A-07), by its instance id. Those without one are not here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub action_sets: BTreeMap<String, ActionSets>,
}

/// The presets of one device in one profile. The first one has no mark in the keys of its bindings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ActionSets {
    /// Those made besides the first one, each on its side of the knob.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub on: BTreeSet<Preset>,
    /// Turned off by the user, the first one as well: the bindings are kept, and the nearest that is
    /// on is used in its place. One is always on.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub off: BTreeSet<Preset>,
    /// The side of the first one, when it is not `first_side`. While it is the only one of a device
    /// with a knob it goes with the knob, and this is not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<Preset>,
    /// The names given to them: `left`, `top`, `right`, and `default` for the first one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
}

/// A side of the MASTER knob, and the preset made for it (A-07). On a device without the knob they are
/// the buttons 1, 2 and 3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Left,
    #[default]
    Top,
    Right,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Left, Preset::Top, Preset::Right];

    fn mark(self) -> &'static str {
        match self {
            Preset::Left => "@left:",
            Preset::Top => "@top:",
            Preset::Right => "@right:",
        }
    }
}

/// The first set of an FM-1 is Top, and that of the others 1. Told by the id, which starts with the
/// model: the bindings of a device that was removed are still here.
fn is_fm1(device: &str) -> bool {
    device == "fm1" || device.starts_with("fm1-")
}

/// Where the first preset of a device is until the user has it elsewhere.
fn first_side(device: &str) -> Preset {
    if is_fm1(device) {
        Preset::Top
    } else {
        Preset::Left
    }
}

/// `fm1/btn.FX` in the preset: `@left:fm1/btn.FX`. In front of the id: version 1.1.0 takes what
/// follows one for the id of another unit.
pub fn key_in(preset: Option<Preset>, key: &str) -> String {
    format!("{}{key}", preset.map_or("", Preset::mark))
}

/// The other way round.
pub fn split_preset(name: &str) -> (&str, Option<Preset>) {
    Preset::ALL
        .into_iter()
        .find_map(|p| Some((name.strip_prefix(p.mark())?, Some(p))))
        .unwrap_or((name, None))
}

/// The device of `fm1/btn.FX`.
pub fn device_of(key: &str) -> &str {
    key.split_once('/').map_or(key, |(device, _)| device)
}

impl ActionSets {
    /// The side of the first one.
    fn home_on(&self, device: &str) -> Preset {
        self.home
            .filter(|_| is_fm1(device))
            .unwrap_or_else(|| first_side(device))
    }

    pub fn is_on(&self, device: &str, side: Preset) -> bool {
        if side == self.home_on(device) {
            !self.off.contains(&side)
        } else {
            self.on.contains(&side)
        }
    }

    /// The one that is used: Top on an FM-1 and 1 on the others, or the nearest that is on. `None` is
    /// the first one, which has no mark in its keys.
    fn in_use(&self, device: &str) -> Option<Preset> {
        let home = self.home_on(device);
        let nearest = if is_fm1(device) {
            [Preset::Top, Preset::Left, Preset::Right]
        } else {
            Preset::ALL
        };
        nearest
            .into_iter()
            .find(|s| self.is_on(device, *s))
            .filter(|s| *s != home)
    }
}

impl Profile {
    /// The preset this device uses (`ActionSets::in_use`).
    pub fn preset(&self, device: &str) -> Option<Preset> {
        self.action_sets.get(device)?.in_use(device)
    }

    /// Whether this side has a preset that is on.
    fn has_set(&self, device: &str, side: Preset) -> bool {
        self.action_sets
            .get(device)
            .is_some_and(|sets| sets.is_on(device, side))
    }

    /// Older versions keep the bindings of the presets, but not that there are any.
    pub fn find_presets(&mut self) {
        let mut marked = BTreeSet::new();
        for key in self.bindings.keys() {
            if let (key, Some(p)) = split_preset(key) {
                let sets = self
                    .action_sets
                    .entry(device_of(key).to_string())
                    .or_default();
                marked.insert((device_of(key).to_string(), p));
                if !sets.off.contains(&p) {
                    sets.on.insert(p);
                }
            }
        }
        // The side of the first one is not kept by them either. It must be one that no other has.
        for (device, sets) in &mut self.action_sets {
            // Off wins, as on the pages (`presetState`).
            sets.on.retain(|p| !sets.off.contains(p));
            let other = |p: &Preset| sets.on.contains(p) || marked.contains(&(device.clone(), *p));
            let made = |p: &Preset| other(p) || sets.off.contains(p);
            let sides: &[Preset] = if is_fm1(device) {
                &[Preset::Top, Preset::Left, Preset::Right]
            } else {
                sets.home = None;
                &[Preset::Left]
            };
            if other(&sets.home.unwrap_or(sides[0])) {
                let free = *sides.iter().find(|p| !made(p)).unwrap_or(&sides[0]);
                sets.home = is_fm1(device).then_some(free);
                sets.on.remove(&free);
                sets.off.remove(&free);
            }
            // One is always on.
            if sets.on.is_empty() {
                let home = sets.home_on(device);
                sets.off.remove(&home);
            }
        }
    }
}

pub fn validate_profile(p: &Profile) -> Result<(), String> {
    if p.id.trim().is_empty() {
        return Err(t("プロファイルのIDが空です").into());
    }
    if p.name.trim().is_empty() || p.name.chars().count() > LABEL_MAX {
        return Err(tf!("プロファイル名は1〜{LABEL_MAX}文字にしてください"; LABEL_MAX = LABEL_MAX));
    }
    for name in p.action_sets.values().flat_map(|s| s.names.values()) {
        if name.trim().is_empty() || name.chars().count() > PRESET_NAME_MAX {
            return Err(
                tf!("アクションセット名は1〜{PRESET_NAME_MAX}文字にしてください"; PRESET_NAME_MAX = PRESET_NAME_MAX),
            );
        }
    }
    if p.id != COMMON_PROFILE {
        let app = p.app.as_deref().unwrap_or("").trim();
        if app.is_empty() {
            return Err(tf!(
                "プロファイル「{}」の対象アプリケーションが指定されていません",
                p.name
            ));
        }
    }
    for (key, b) in &p.bindings {
        validate_binding(key, b)?;
    }
    Ok(())
}

fn check_unit(unit: &str) -> Result<(), String> {
    if unit.trim().is_empty() || unit.chars().count() > crate::midi::UNIT_MAX {
        return Err(t("デバイスの識別番号が正しくありません").into());
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub format: String,
    pub version: u32,
    #[serde(default = "default_long_press_ms")]
    pub long_press_ms: u32,
    #[serde(default)]
    pub wip_account_name: String,
    #[serde(default)]
    pub show_in_dock: bool,
    /// Windows: the "Patty keeps running in the system tray" notice was shown on the first close.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub close_hint_shown: bool,
    /// The main window was closed (hidden) when Patty last ran; the next launch starts hidden too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window_hidden: bool,
    pub devices: Vec<Instance>,
    /// Units turned down when asked, as 1.2.0 and older keep them. Still read, so that their files open,
    /// but no longer looked at: the page keeps what is not to be asked about (F-01).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declined_units: Vec<String>,
    /// Models (layout ids) turned down, the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declined_layouts: Vec<String>,
    pub profiles: Vec<Profile>,
    /// The preset picked in 1.2.0 on a device without a knob for it: by profile, and by device. Not
    /// used any more, and kept with the presets.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sets_in_use: BTreeMap<String, BTreeMap<String, Preset>>,
    /// What the MASTER knob of the FM-1 switches; not there until it was chosen (`MasterSwitch::FIRST`).
    #[serde(
        default,
        deserialize_with = "MasterSwitch::read",
        skip_serializing_if = "Option::is_none"
    )]
    pub master_switch: Option<MasterSwitch>,
}

/// How many declined units / models are kept: the oldest go first.
pub const DECLINED_MAX: usize = 32;

fn default_long_press_ms() -> u32 {
    LONG_PRESS_DEFAULT_MS
}

impl Config {
    /// A "no" to adding a unit or a model ends once it has a device: deleted later, it is asked
    /// about again.
    pub fn forget_declined_devices(&mut self) {
        let devices = &self.devices;
        self.declined_units
            .retain(|u| !devices.iter().any(|d| d.unit.as_ref() == Some(u)));
        self.declined_layouts
            .retain(|l| !devices.iter().any(|d| d.layout == *l));
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            format: FORMAT.into(),
            version: VERSION,
            long_press_ms: LONG_PRESS_DEFAULT_MS,
            wip_account_name: String::new(),
            show_in_dock: false,
            close_hint_shown: false,
            window_hidden: false,
            // Both from the start (F-01): what is not plugged in can be set up all the same.
            devices: vec![
                Instance::new("fm1", "fm1", "FM-1"),
                Instance::new("smc-1", "smc-pad-pocket", "SMC-PAD Pocket 1"),
            ],
            declined_units: Vec::new(),
            declined_layouts: Vec::new(),
            profiles: vec![Profile {
                id: COMMON_PROFILE.into(),
                name: "共通プロファイル".into(),
                app: None,
                bindings: BTreeMap::new(),
                action_sets: Default::default(),
            }],
            sets_in_use: Default::default(),
            master_switch: None,
        }
    }
}

impl Config {
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn profile_mut(&mut self, id: &str) -> Option<&mut Profile> {
        self.profiles.iter_mut().find(|p| p.id == id)
    }

    /// Finds the app-specific profile matching a frontmost app name / executable / bundle path.
    /// Only the first profile for an app would ever be used. Not part of `validate`: settings that
    /// already have two must still open.
    pub fn check_one_profile_per_app(&self) -> Result<(), String> {
        let mut seen = std::collections::HashMap::new();
        for p in self.profiles.iter().filter(|p| p.id != COMMON_PROFILE) {
            let app = normalize_app_id(p.app.as_deref().unwrap_or(&p.name));
            if let Some(first) = seen.insert(app, &p.name) {
                return Err(
                    tf!("同じアプリケーションのプロファイルが2つあります (「{first}」と「{}」)", p.name; first = first),
                );
            }
        }
        Ok(())
    }

    pub fn profile_for_app(&self, app_name: &str) -> Option<&Profile> {
        let needle = normalize_app_id(app_name);
        if needle.is_empty() {
            return None;
        }
        self.profiles.iter().find(|p| {
            if p.id == COMMON_PROFILE {
                return false;
            }
            let target = p.app.as_deref().unwrap_or(&p.name);
            app_matches(target, &needle)
        })
    }

    /// Makes the presets fit the bindings, and forgets what was picked and is not there any more.
    pub fn tidy_sets(&mut self) {
        self.profiles.iter_mut().for_each(Profile::find_presets);
        let profiles = &self.profiles;
        self.sets_in_use.retain(|id, devices| {
            let profile = profiles.iter().find(|p| p.id == *id);
            devices.retain(|device, side| {
                !is_fm1(device) && profile.is_some_and(|p| p.has_set(device, *side))
            });
            !devices.is_empty()
        });
        // While 1 is off, another one is in use: that is noted, so 1 does not take over when it is on
        // again. The same as for the others.
        for p in &self.profiles {
            for (device, sets) in &p.action_sets {
                if !is_fm1(device) && !sets.is_on(device, Preset::Left) {
                    let Some(used) = sets.in_use(device) else {
                        continue;
                    };
                    let picked = self.sets_in_use.entry(p.id.clone()).or_default();
                    picked.entry(device.clone()).or_insert(used);
                }
            }
        }
    }

    /// Looks up the binding in the active profile and reports whether it is the common profile.
    pub fn effective_binding_with_source(
        &self,
        active_profile_id: &str,
        key: &str,
    ) -> Option<(Binding, bool)> {
        self.profile(active_profile_id)
            .and_then(|p| p.bindings.get(key))
            .cloned()
            .map(|b| (b, active_profile_id == COMMON_PROFILE))
    }

    /// Resolves the binding for `key` in the active profile.
    #[cfg(test)]
    pub fn effective_binding(&self, active_profile_id: &str, key: &str) -> Option<Binding> {
        self.effective_binding_with_source(active_profile_id, key)
            .map(|(b, _)| b)
    }

    /// Checks everything a hand-edited or old file could get wrong. Returns a message for the user.
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(tf!(
                "Pattyの設定ファイルではありません (format: {})",
                self.format
            ));
        }
        if self.version != VERSION {
            return Err(tf!(
                "このバージョンの設定ファイルには対応していません (version: {})",
                self.version
            ));
        }
        if !(150..=2000).contains(&self.long_press_ms) {
            return Err(tf!(
                "長押しの判定時間は0.15〜2秒にしてください ({}秒)",
                f64::from(self.long_press_ms) / 1000.0
            ));
        }
        if self.profile(COMMON_PROFILE).is_none() {
            return Err(t("標準プロファイルがありません").into());
        }
        let mut device_ids = std::collections::HashSet::new();
        for d in &self.devices {
            if d.id.trim().is_empty() {
                return Err(t("デバイスのIDが空です").into());
            }
            if !device_ids.insert(d.id.clone()) {
                return Err(tf!("同じデバイスIDが重複しています ({})", d.id));
            }
            if d.name.trim().is_empty() || d.name.chars().count() > DEVICE_NAME_MAX {
                return Err(
                    tf!("デバイス名は1〜{DEVICE_NAME_MAX}文字にしてください"; DEVICE_NAME_MAX = DEVICE_NAME_MAX),
                );
            }
            if !crate::layouts::is_known_layout(&d.layout) {
                return Err(tf!("未対応のデバイスレイアウトです ({})", d.layout));
            }
            if let Some(ch) = d.channel
                && !(1..=16).contains(&ch)
            {
                return Err(tf!("MIDIチャンネルは1〜16にしてください ({ch})"; ch = ch));
            }
            if !(SHIFT_MIN..=SHIFT_MAX).contains(&d.shift) {
                return Err(
                    tf!("ノートのずらし量は{SHIFT_MIN}〜{SHIFT_MAX}にしてください ({})", d.shift; SHIFT_MIN = SHIFT_MIN, SHIFT_MAX = SHIFT_MAX),
                );
            }
            if let Some(unit) = &d.unit {
                check_unit(unit)?;
                if self
                    .devices
                    .iter()
                    .filter(|o| o.layout == d.layout && o.unit.as_ref() == Some(unit))
                    .count()
                    > 1
                {
                    return Err(tf!("同じデバイスが重複して追加されています ({})", d.name));
                }
            }
        }
        if self.declined_units.len() > DECLINED_MAX || self.declined_layouts.len() > DECLINED_MAX {
            return Err(t("追加しないデバイスの記録が多すぎます").into());
        }
        self.declined_units.iter().try_for_each(|u| check_unit(u))?;
        if let Some(l) = self
            .declined_layouts
            .iter()
            .find(|l| !crate::layouts::is_known_layout(l))
        {
            return Err(tf!("未対応のデバイスレイアウトです ({l})"; l = l));
        }
        let mut ids = std::collections::HashSet::new();
        for p in &self.profiles {
            validate_profile(p)?;
            if !ids.insert(p.id.clone()) {
                return Err(tf!("同じプロファイルIDが重複しています ({})", p.id));
            }
        }
        Ok(())
    }
}

/// Normalizes an application name or path (`"/Applications/CLIP STUDIO.app"` -> `"clip studio"`,
/// `"Photoshop.exe"` -> `"photoshop"`).
pub fn normalize_app_id(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    let stem = base
        .strip_suffix(".app")
        .or_else(|| base.strip_suffix(".APP"))
        .or_else(|| base.strip_suffix(".exe"))
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    stem.trim().to_lowercase()
}

fn app_matches(profile_target: &str, normalized_front: &str) -> bool {
    let a = normalize_app_id(profile_target);
    !a.is_empty() && a == normalized_front
}

pub fn validate_binding(key: &str, b: &Binding) -> Result<(), String> {
    for l in [&b.label, &b.long_label].into_iter().flatten() {
        if l.chars().count() > DISPLAY_NAME_MAX {
            return Err(
                tf!("{key}: 表示名は{DISPLAY_NAME_MAX}文字までです"; key = key, DISPLAY_NAME_MAX = DISPLAY_NAME_MAX),
            );
        }
    }
    // A knob direction has no long press, so no long-press icon either.
    let is_knob = key.ends_with(":cw") || key.ends_with(":ccw");
    if is_knob && (b.long_icon.is_some() || b.long_icon_image.is_some()) {
        return Err(tf!("{key}: ノブには長押しのアイコンを付けられません"; key = key));
    }
    for icon in [&b.icon, &b.long_icon].into_iter().flatten() {
        let ok = !icon.is_empty()
            && icon.len() <= ICON_NAME_MAX
            && icon
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !ok {
            return Err(tf!("{key}: アイコンの名前が正しくありません"; key = key));
        }
    }
    for img_id in [&b.icon_image, &b.long_icon_image].into_iter().flatten() {
        if !crate::icons::is_valid_icon_image_id(img_id) {
            return Err(tf!("{key}: アイコン画像のIDが正しくありません"; key = key));
        }
    }
    let is_hex_color = |s: &str| {
        s.len() == 7
            && s.starts_with('#')
            && s.as_bytes()[1..].iter().all(|c| c.is_ascii_hexdigit())
    };
    for color in [&b.highlight, &b.long_highlight].into_iter().flatten() {
        if !is_hex_color(color) {
            return Err(tf!("{key}: 強調色の形式が正しくありません"; key = key));
        }
    }
    if is_knob
        && (b.long_highlight.is_some()
            || b.long_highlight_start.is_some()
            || b.long_highlight_end.is_some())
    {
        return Err(tf!("{key}: ノブには長押しの強調色を設定できません"; key = key));
    }
    let check_hl_range =
        |start: Option<usize>, end: Option<usize>, lbl: &Option<String>| match (start, end) {
            (None, None) => Ok(()),
            (Some(s), Some(e)) => {
                let len = lbl.as_deref().map_or(0, |t| t.chars().count());
                if s < e && e <= len {
                    Ok(())
                } else {
                    Err(tf!("{key}: 強調の範囲が正しくありません"; key = key))
                }
            }
            _ => Err(tf!("{key}: 強調の範囲が正しくありません"; key = key)),
        };
    check_hl_range(b.highlight_start, b.highlight_end, &b.label)?;
    check_hl_range(b.long_highlight_start, b.long_highlight_end, &b.long_label)?;
    if b.icon.is_some() && b.icon_image.is_some() {
        return Err(tf!("{key}: アイコンと画像はどちらか1つだけ指定してください"; key = key));
    }
    if b.long_icon.is_some() && b.long_icon_image.is_some() {
        return Err(
            tf!("{key}: 長押しのアイコンと画像はどちらか1つだけ指定してください"; key = key),
        );
    }
    if is_knob && b.long_press_draft.is_some() {
        return Err(tf!("{key}: ノブには長押しを設定できません"; key = key));
    }
    for draft in [&b.press_draft, &b.long_press_draft].into_iter().flatten() {
        if !draft["type"].is_string() || draft.to_string().len() > DRAFT_MAX {
            return Err(tf!("{key}: 設定の途中のアクションが正しくありません"; key = key));
        }
    }
    for a in [&b.press, &b.long_press].into_iter().flatten() {
        validate_action(a, false).map_err(|e| format!("{key}: {e}"))?;
        if a.is_hold() && is_knob {
            return Err(tf!("{key}: ノブは入力し続ける設定にできません"; key = key));
        }
        // A knob fires on every notch: only what is fine to repeat.
        if is_knob
            && !matches!(
                a,
                Action::Key { .. }
                    | Action::Menu { .. }
                    | Action::Mouse { .. }
                    | Action::Media {
                        key: MediaKey::VolumeUp | MediaKey::VolumeDown
                    }
            )
        {
            return Err(
                tf!("{key}: ノブに設定できるのはショートカット・メニュー・マウス・音量だけです"; key = key),
            );
        }
    }
    if b.long_press.is_some() {
        if is_knob {
            return Err(tf!("{key}: ノブには長押しを設定できません"; key = key));
        }
        if b.press.as_ref().is_some_and(Action::is_hold) {
            return Err(
                tf!("{key}: 長押しを使用するときは、短押しのアクションを「入力し続ける」にできません"; key = key),
            );
        }
        if b.long_press.as_ref().is_some_and(Action::is_hold) {
            return Err(tf!("{key}: 長押しのアクションは「入力し続ける」にできません"; key = key));
        }
    }
    Ok(())
}

/// Paths in the home folder are written as `~/…`, so that the settings go on working under another user name.
pub fn load(path: &Path) -> Result<Config, String> {
    load_at_home(path, crate::home_directory().as_deref())
}

fn load_at_home(path: &Path, home: Option<&str>) -> Result<Config, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => {
            return Err(tf!("設定ファイルを読み込めませんでした ({}): {e}", path.display(); e = e));
        }
    };
    let mut config: Config = serde_json::from_str(&text).map_err(
        |e| tf!("設定ファイルの形式が正しくありません ({}): {e}", path.display(); e = e),
    )?;
    crate::home_path::expand(&mut config, home)?;
    config.tidy_sets();
    config.validate().map_err(wrong_in_file)?;
    Ok(config)
}

/// What a check found in a settings file: the same checks also answer what is done on the screen, where no file is
/// to blame.
pub(crate) fn wrong_in_file(why: String) -> String {
    if why.contains(t("設定ファイル")) {
        return why;
    }
    tf!("設定ファイルの内容が正しくありません。{why}"; why = why)
}

pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    save_at_home(path, config, crate::home_directory().as_deref())
}

fn save_at_home(path: &Path, config: &Config, home: Option<&str>) -> Result<(), String> {
    config.validate()?;
    let config = &crate::home_path::portable(config, home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(
            |e| tf!("設定フォルダを作成できませんでした ({}): {e}", dir.display(); e = e),
        )?;
    }
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| tf!("設定を書き出せませんでした: {e}"; e = e))?;
    let tmp: PathBuf = path.with_extension("json.tmp");
    // On the disk before it takes the place of the old one, or a power cut could leave neither.
    fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all((json + "\n").as_bytes())?;
            f.sync_all()
        })
        .map_err(|e| tf!("設定を保存できませんでした ({}): {e}", tmp.display(); e = e))?;
    crate::replace_file(&tmp, path)
        .map_err(|e| tf!("設定を保存できませんでした ({}): {e}", path.display(); e = e))?;
    Ok(())
}

/// How many dated backups of the settings are kept.
pub const BACKUP_KEEP: usize = 3;

/// The folder next to `path` that holds the dated backups and nothing else: the import dialog
/// opens in it.
pub fn backup_dir(path: &Path) -> PathBuf {
    path.with_file_name("backups")
}

/// `backups/YYYYMMDD-HHMMSS.json` next to `path`, in JST like the names of exported
/// files. It ends in `.json` so that the import dialog can pick it.
pub fn backup_path(path: &Path, unix_secs: i64) -> PathBuf {
    let s = (unix_secs + 9 * 3600).rem_euclid(86_400);
    let stamp = format!(
        "{}-{:02}{:02}{:02}",
        crate::format_date_yyyymmdd(unix_secs),
        s / 3600,
        s / 60 % 60,
        s % 60
    );
    backup_dir(path).join(format!("{stamp}.json"))
}

fn is_backup_name(name: &str) -> bool {
    let Some(stamp) = name.strip_suffix(".json") else {
        return false;
    };
    stamp.len() == 15
        && stamp.bytes().enumerate().all(|(i, c)| {
            if i == 8 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

/// Removes all but the newest `BACKUP_KEEP` dated backups in `dir`. Other files are left alone.
/// `made` is the backup that was just written: it stays even when its name sorts before the others
/// (a clock that was set back), since it is the one the user may want to go back to.
pub fn prune_backups(dir: &Path, made: &Path) -> Result<(), String> {
    let made = made.file_name().and_then(|n| n.to_str());
    let entries = fs::read_dir(dir).map_err(
        |e| tf!("設定のバックアップの一覧を読み込めませんでした ({}): {e}", dir.display(); e = e),
    )?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| {
            tf!("設定のバックアップの一覧を読み込めませんでした ({}): {e}", dir.display(); e = e)
        })?;
        if let Some(name) = entry.file_name().to_str()
            && is_backup_name(name)
            && Some(name) != made
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    let keep = BACKUP_KEEP - usize::from(made.is_some());
    let old = names.len().saturating_sub(keep);
    for name in &names[..old] {
        let p = dir.join(name);
        fs::remove_file(&p).map_err(
            |e| tf!("古い設定のバックアップを削除できませんでした ({}): {e}", p.display(); e = e),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_master_knob_switches_is_kept_once_chosen() {
        let mut config = Config::default();
        let json = serde_json::to_value(&config).unwrap();
        assert!(json.get("masterSwitch").is_none());
        config.master_switch = Some(MasterSwitch::None);
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["masterSwitch"], "none");
        assert_eq!(serde_json::from_value::<Config>(json).unwrap(), config);
    }

    #[test]
    fn backups_are_dated_and_only_the_newest_three_stay() {
        let dir = std::env::temp_dir().join(format!("patty-backups-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        // 2026-12-21 15:30:12 JST
        let at = 1_797_834_612;
        let dir = backup_dir(&path);
        assert_eq!(dir, path.with_file_name("backups"));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(backup_path(&path, at), dir.join("20261221-153012.json"));
        for i in 0..5 {
            fs::write(backup_path(&path, at + i * 86_400), "{}").unwrap();
        }
        for other in [
            "config.json.bak",
            "config.json.broken.bak",
            "x.json",
            "patty-config-20261221.json",
        ] {
            fs::write(dir.join(other), "{}").unwrap();
        }
        prune_backups(&dir, &backup_path(&path, at + 4 * 86_400)).unwrap();
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "20261223-153012.json",
                "20261224-153012.json",
                "20261225-153012.json",
                "config.json.bak",
                "config.json.broken.bak",
                "patty-config-20261221.json",
                "x.json",
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_backup_just_made_stays_when_the_clock_was_set_back() {
        let dir = std::env::temp_dir().join(format!("patty-backups-back-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in [
            "20270101-000000.json",
            "20270102-000000.json",
            "20270103-000000.json",
        ] {
            fs::write(dir.join(name), "{}").unwrap();
        }
        let made = dir.join("20261221-153012.json");
        fs::write(&made, "{}").unwrap();
        prune_backups(&dir, &made).unwrap();
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "20261221-153012.json",
                "20270102-000000.json",
                "20270103-000000.json"
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_and_macros_have_a_limit() {
        let text = |n: usize| Action::Text {
            text: "あ".repeat(n),
        };
        assert!(validate_action(&text(100), false).is_ok());
        assert!(validate_action(&text(101), false).is_err());
        let macro_of = |n: usize| Action::Sequence {
            steps: vec![text(1); n],
        };
        assert!(validate_action(&macro_of(10), false).is_ok());
        assert!(validate_action(&macro_of(11), false).is_err());
    }

    #[test]
    fn account_name_is_one_short_line() {
        assert_eq!(clean_account_name("@日本語"), "@日本語");
        assert_eq!(clean_account_name("@a\nb\t"), "@ab");
        assert_eq!(
            clean_account_name(&"あ".repeat(99)).chars().count(),
            LABEL_MAX
        );
    }

    #[test]
    fn wip_account_name_defaults_for_old_config_and_round_trips() {
        let mut json = serde_json::to_value(Config::default()).unwrap();
        assert_eq!(json["wipAccountName"], "");
        json.as_object_mut().unwrap().remove("wipAccountName");
        let mut config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.version, VERSION);
        assert!(config.wip_account_name.is_empty());
        config.wip_account_name = "@日本語".into();
        let config: Config = serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        assert_eq!(config.wip_account_name, "@日本語");
    }

    fn key(k: &str, hold: bool) -> Action {
        Action::Key {
            key: k.into(),
            mods: vec![Modifier::Cmd],
            hold,
        }
    }

    #[test]
    fn default_is_valid_and_round_trips() {
        let c = Config::default();
        assert!(!c.show_in_dock);
        c.validate().unwrap();
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);

        // Older config files without `showInDock` deserialize with `show_in_dock: false`.
        let mut raw = serde_json::to_value(&c).unwrap();
        raw.as_object_mut().unwrap().remove("showInDock");
        let from_old: Config = serde_json::from_value(raw).unwrap();
        assert!(!from_old.show_in_dock);
        assert_eq!(from_old, c);

        // `showInDock: true` round-trips cleanly.
        let with_dock = Config {
            show_in_dock: true,
            ..Default::default()
        };
        let back_dock: Config =
            serde_json::from_str(&serde_json::to_string(&with_dock).unwrap()).unwrap();
        assert!(back_dock.show_in_dock);
    }

    #[test]
    fn rules() {
        let ok = Binding {
            label: Some("取り消し".into()),
            press: Some(key("KeyZ", false)),
            long_label: Some("別名で保存".into()),
            long_press: Some(key("KeyS", false)),
            icon: None,
            icon_image: None,
            long_icon: None,
            long_icon_image: None,
            ..Default::default()
        };
        validate_binding("fm1/btn.FX", &ok).unwrap();
        let hold_and_long = Binding {
            press: Some(key("KeyZ", true)),
            long_press: Some(key("KeyS", false)),
            ..Default::default()
        };
        assert!(validate_binding("fm1/btn.FX", &hold_and_long).is_err());
        let knob_long = Binding {
            press: Some(key("KeyZ", false)),
            long_press: Some(key("KeyS", false)),
            ..Default::default()
        };
        assert!(validate_binding("fm1/knob.KNOB1:cw", &knob_long).is_err());
        let knob_hold = Binding {
            press: Some(key("KeyZ", true)),
            ..Default::default()
        };
        assert!(validate_binding("fm1/knob.KNOB1:cw", &knob_hold).is_err());
        let bad_key = Binding {
            press: Some(key("Nope", false)),
            ..Default::default()
        };
        assert!(validate_binding("fm1/btn.FX", &bad_key).is_err());
    }

    #[test]
    fn other_actions() {
        let menu = Action::Menu {
            path: vec!["レイヤー".into(), "新規レイヤー".into()],
        };
        let seq = Action::Sequence {
            steps: vec![
                key("KeyA", false),
                Action::Wait { ms: 200 },
                Action::Text {
                    text: "こんにちは".into(),
                },
                menu.clone(),
            ],
        };
        validate_action(&seq, false).unwrap();
        assert!(validate_action(&Action::Wait { ms: 100 }, false).is_err());
        assert!(validate_action(&Action::Menu { path: vec![] }, false).is_err());
        assert!(
            validate_action(
                &Action::Sequence {
                    steps: vec![seq.clone()]
                },
                false
            )
            .is_err()
        );
        assert!(
            validate_action(
                &Action::Sequence {
                    steps: vec![key("KeyA", true)]
                },
                false
            )
            .is_err()
        );
        validate_action(
            &Action::Open {
                target: "/Applications/TextEdit.app".into(),
                folder: false,
            },
            false,
        )
        .unwrap();
        let old: Action = serde_json::from_str(r#"{"type":"open","target":"/tmp"}"#).unwrap();
        assert!(matches!(old, Action::Open { folder: false, .. }));
        let raw = r#"{"type":"open","target":"/tmp","folder":true}"#;
        let folder: Action = serde_json::from_str(raw).unwrap();
        assert_eq!(serde_json::to_string(&folder).unwrap(), raw);
        assert!(!serde_json::to_string(&old).unwrap().contains("folder"));
        assert!(
            validate_action(
                &Action::Open {
                    target: " ".into(),
                    folder: false
                },
                false
            )
            .is_err()
        );
        let mouse = Action::Mouse {
            at: MouseAt::Point,
            x: Some(10.0),
            y: Some(20.0),
            button: MouseButton::Left,
            clicks: 2,
            display: None,
        };
        validate_action(&mouse, false).unwrap();
        // B-03: from the corner of a display, the point lies on that display.
        let on_display = |x: f64, y: f64| Action::Mouse {
            at: MouseAt::Point,
            x: Some(x),
            y: Some(y),
            display: Some(MouseDisplay {
                x: -1920.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0,
            }),
            button: MouseButton::Left,
            clicks: 1,
        };
        validate_action(&on_display(0.0, 1079.0), false).unwrap();
        for (x, y) in [(1920.0, 10.0), (-1.0, 10.0), (10.0, 1080.0)] {
            assert!(validate_action(&on_display(x, y), false).is_err());
        }
        let middle: Action = serde_json::from_str(
            r#"{"type":"mouse","at":"cursor","x":null,"y":null,"button":"middle"}"#,
        )
        .unwrap();
        validate_action(&middle, false).unwrap();
        assert!(matches!(
            middle,
            Action::Mouse {
                button: MouseButton::Middle,
                at: MouseAt::Cursor,
                ..
            }
        ));
        // The JSON shape the window sends (v0.1.0 without `at` defaults to Point).
        let parsed: Action = serde_json::from_str(r#"{"type":"mouse","x":1,"y":2}"#).unwrap();
        assert_eq!(
            parsed,
            Action::Mouse {
                at: MouseAt::Point,
                x: Some(1.0),
                y: Some(2.0),
                button: MouseButton::Left,
                clicks: 1,
                display: None,
            }
        );
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("patty-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut c = Config::default();
        c.profile_mut(COMMON_PROFILE).unwrap().bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                press: Some(key("KeyZ", false)),
                ..Default::default()
            },
        );
        save(&path, &c).unwrap();
        assert_eq!(load(&path).unwrap(), c);
        assert_eq!(load(&dir.join("missing.json")).unwrap(), Config::default());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn settings_follow_the_home_folder() {
        let dir = std::env::temp_dir().join(format!("patty-home-{}", std::process::id()));
        let path = dir.join("config.json");
        let with = |file: &str, other: &str, before: &str| {
            let open = |target: &str| serde_json::json!({ "type": "open", "target": target });
            let mut c = Config::default();
            c.profile_mut(COMMON_PROFILE).unwrap().bindings = serde_json::from_value(serde_json::json!({
                "fm1/btn.FX": {
                    "press": { "type": "sequence", "steps": [open(file)] },
                    "pressDraft": { "type": "sequence", "steps": [
                        { "type": "open", "target": file, "was": [{ "type": "open", "folder": true, "target": before }] },
                    ] },
                    "longPress": open(other),
                },
            }))
            .unwrap();
            c
        };
        let mac = with("/Users/a/絵/x.clip", "/Applications/A.app", "/Users/a");
        let text = || fs::read_to_string(&path).unwrap();

        // As 1.2.0 wrote it: read as it is, and written the new way from the next change on.
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, serde_json::to_string(&mac).unwrap()).unwrap();
        assert_eq!(load_at_home(&path, Some("/Users/a")).unwrap(), mac);
        assert!(text().contains("/Users/a"));
        save_at_home(&path, &mac, Some("/Users/a")).unwrap();
        assert!(!text().contains("/Users/a") && text().contains("~/絵/x.clip"));

        // The same file under the same name, under another one, and on Windows and back.
        assert_eq!(load_at_home(&path, Some("/Users/a")).unwrap(), mac);
        let renamed = with("/Users/b/絵/x.clip", "/Applications/A.app", "/Users/b");
        assert_eq!(load_at_home(&path, Some("/Users/b")).unwrap(), renamed);
        let windows = with(
            r"C:\Users\b\絵\x.clip",
            "/Applications/A.app",
            r"C:\Users\b",
        );
        assert_eq!(load_at_home(&path, Some(r"C:\Users\b")).unwrap(), windows);
        save_at_home(&path, &windows, Some(r"C:\Users\b")).unwrap();
        assert_eq!(load_at_home(&path, Some("/Users/a")).unwrap(), mac);

        // Without a home folder nothing is lost: saved as it is, and a file that needs one is refused, not emptied.
        let before = text();
        assert!(load_at_home(&path, None).is_err());
        assert_eq!(text(), before);
        save_at_home(&path, &mac, None).unwrap();
        assert_eq!(load_at_home(&path, None).unwrap(), mac);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_draft_is_kept_but_never_runs() {
        let json = serde_json::json!({
            "press": { "type": "sequence", "steps": [{ "type": "text", "text": "B" }] },
            "pressDraft": { "type": "sequence", "steps": [
                { "type": "open", "folder": true, "target": "", "was": [{ "type": "url", "url": "https://example.com/" }] },
                { "type": "text", "text": "B" },
            ] },
        });
        let b: Binding = serde_json::from_value(json.clone()).unwrap();
        validate_binding("fm1/btn.FX", &b).unwrap();
        assert_eq!(serde_json::to_value(&b).unwrap(), json);
        assert!(matches!(&b.press, Some(Action::Sequence { steps }) if steps.len() == 1));

        let only = Binding {
            press_draft: b.press_draft.clone(),
            ..Default::default()
        };
        assert!(!only.is_empty());
        let bad = |draft| Binding {
            press_draft: Some(draft),
            ..Default::default()
        };
        assert!(validate_binding("fm1/btn.FX", &bad(serde_json::json!("text"))).is_err());
        let long = serde_json::json!({ "type": "text", "text": "x".repeat(DRAFT_MAX) });
        assert!(validate_binding("fm1/btn.FX", &bad(long)).is_err());
    }

    #[test]
    fn app_profiles_use_their_own_bindings() {
        let mut c = Config::default();
        c.profile_mut(COMMON_PROFILE).unwrap().bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                label: Some("共通の取り消し".into()),
                press: Some(key("KeyZ", false)),
                ..Default::default()
            },
        );
        c.profile_mut(COMMON_PROFILE).unwrap().bindings.insert(
            "fm1/btn.SEL".into(),
            Binding {
                label: Some("共通の保存".into()),
                press: Some(key("KeyS", false)),
                ..Default::default()
            },
        );
        let mut csp_bindings = BTreeMap::new();
        csp_bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                label: Some("クリスタ専用".into()),
                press: Some(key("KeyP", false)),
                ..Default::default()
            },
        );
        c.profiles.push(Profile {
            id: "app:clip-studio-paint".into(),
            name: "CLIP STUDIO PAINT".into(),
            app: Some("CLIP STUDIO PAINT".into()),
            bindings: csp_bindings,
            action_sets: Default::default(),
        });
        c.validate().unwrap();

        assert_eq!(
            c.profile_for_app("/Applications/CLIP STUDIO PAINT.app")
                .map(|p| p.id.as_str()),
            Some("app:clip-studio-paint")
        );
        assert_eq!(
            c.profile_for_app("CLIP STUDIO PAINT.exe")
                .map(|p| p.id.as_str()),
            Some("app:clip-studio-paint")
        );
        assert!(c.profile_for_app("Finder").is_none());

        assert_eq!(
            c.effective_binding("app:clip-studio-paint", "fm1/btn.FX")
                .unwrap()
                .label
                .as_deref(),
            Some("クリスタ専用")
        );
        assert_eq!(
            c.effective_binding(COMMON_PROFILE, "fm1/btn.SEL")
                .unwrap()
                .label
                .as_deref(),
            Some("共通の保存")
        );
        assert!(
            c.effective_binding("app:clip-studio-paint", "fm1/btn.SEL")
                .is_none()
        );
        assert!(
            c.effective_binding("app:clip-studio-paint", "fm1/btn.HOME")
                .is_none()
        );
    }

    #[test]
    fn the_times_a_notch_ran_up_to_1_2_0_are_left_out() {
        let key = "fm1/knob.KNOB1:cw";
        for times in ["0", "3", "99"] {
            let old = format!(r#"{{"press":{{"type":"menu","path":["A"]}},"repeat":{times}}}"#);
            let b: Binding = serde_json::from_str(&old).unwrap();
            assert!(validate_binding(key, &b).is_ok());
            assert!(!serde_json::to_string(&b).unwrap().contains("repeat"));
        }
        // A knob that had nothing but the number has nothing now.
        let b: Binding = serde_json::from_str(r#"{"repeat":3}"#).unwrap();
        assert!(b.is_empty() && validate_binding(key, &b).is_ok());
    }

    #[test]
    fn icon_rules() {
        // Old files without `icon` or `longIcon` still load, and both fields survive a round trip.
        let old: Binding = serde_json::from_str(r#"{"label":"A"}"#).unwrap();
        assert_eq!(old.icon, None);
        assert_eq!(old.long_icon, None);
        let with_icon = Binding {
            icon: Some("paint-bucket".into()),
            long_icon: Some("eraser".into()),
            ..old.clone()
        };
        let json = serde_json::to_string(&with_icon).unwrap();
        assert!(json.contains(r#""icon":"paint-bucket""#));
        assert!(json.contains(r#""longIcon":"eraser""#));
        let back: Binding = serde_json::from_str(&json).unwrap();
        assert_eq!(back, with_icon);
        assert!(validate_binding("fm1/btn.FX", &with_icon).is_ok());
        // An icon (or longIcon) alone keeps the binding.
        assert!(
            !Binding {
                icon: Some("pen".into()),
                ..Binding::default()
            }
            .is_empty()
        );
        assert!(
            !Binding {
                long_icon: Some("eraser".into()),
                ..Binding::default()
            }
            .is_empty()
        );
        // Knobs take an icon (D-03) but no long-press one; names are lowercase words joined by '-'.
        assert!(validate_binding("fm1/knob.KNOB1:cw", &with_icon).is_err());
        assert!(
            validate_binding(
                "fm1/knob.KNOB1:cw",
                &Binding {
                    icon: Some("pen".into()),
                    ..old.clone()
                }
            )
            .is_ok()
        );
        assert!(
            validate_binding(
                "fm1/knob.KNOB1:cw",
                &Binding {
                    long_icon: Some("eraser".into()),
                    ..old.clone()
                }
            )
            .is_err()
        );
        for bad in [
            "",
            "Pen",
            "pen tool",
            "../x",
            &"a".repeat(ICON_NAME_MAX + 1),
        ] {
            let b = Binding {
                icon: Some(bad.to_string()),
                ..old.clone()
            };
            assert!(
                validate_binding("fm1/btn.FX", &b).is_err(),
                "{bad:?} should be rejected for icon"
            );
            let b_long = Binding {
                long_icon: Some(bad.to_string()),
                ..old.clone()
            };
            assert!(
                validate_binding("fm1/btn.FX", &b_long).is_err(),
                "{bad:?} should be rejected for long_icon"
            );
        }
    }

    #[test]
    fn knobs_take_only_shortcuts_menus_clicks_and_the_volume() {
        let with = |a: serde_json::Value| -> Binding {
            serde_json::from_value(serde_json::json!({ "press": a })).unwrap()
        };
        let ok = [
            serde_json::json!({ "type": "key", "key": "KeyA", "mods": [], "hold": false }),
            serde_json::json!({ "type": "menu", "path": ["View", "Zoom In"] }),
            serde_json::json!({ "type": "mouse", "x": 3452, "y": 127 }),
            serde_json::json!({ "type": "mouse", "at": "cursor", "button": "right" }),
            serde_json::json!({ "type": "media", "key": "volumeUp" }),
            serde_json::json!({ "type": "media", "key": "volumeDown" }),
        ];
        for a in ok {
            assert!(validate_binding("fm1/knob.KNOB1:cw", &with(a)).is_ok());
        }
        let url = serde_json::json!({ "type": "url", "url": "https://example.com" });
        let no = [
            serde_json::json!({ "type": "sequence", "steps": [url.clone()] }),
            url,
            serde_json::json!({ "type": "text", "text": "a" }),
            serde_json::json!({ "type": "memo" }),
            serde_json::json!({ "type": "wip" }),
            serde_json::json!({ "type": "media", "key": "mute" }),
            serde_json::json!({ "type": "media", "key": "next" }),
        ];
        for a in no {
            let b = with(a);
            assert!(validate_binding("fm1/knob.KNOB1:cw", &b).is_err());
            assert!(validate_binding("fm1/key.54", &b).is_ok());
        }
    }

    #[test]
    fn effective_binding_with_source_tracks_active_profile() {
        let mut cfg = Config::default();
        let common_binding = Binding {
            label: Some("共通".into()),
            press: Some(key("KeyN", false)),
            ..Binding::default()
        };
        let app_binding = Binding {
            label: Some("アプリ専用".into()),
            press: Some(key("KeyS", false)),
            ..Binding::default()
        };
        cfg.profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert("fm1/btn.FX".into(), common_binding.clone());
        cfg.profile_mut(COMMON_PROFILE)
            .unwrap()
            .bindings
            .insert("fm1/btn.HOME".into(), common_binding.clone());

        let mut app_bindings = BTreeMap::new();
        app_bindings.insert("fm1/btn.HOME".into(), app_binding.clone());
        cfg.profiles.push(Profile {
            id: "app:csp".into(),
            name: "CLIP STUDIO PAINT".into(),
            app: Some("CLIP STUDIO PAINT".into()),
            bindings: app_bindings,
            action_sets: Default::default(),
        });

        // Common profile -> from_common is true.
        assert_eq!(
            cfg.effective_binding_with_source(COMMON_PROFILE, "fm1/btn.FX"),
            Some((common_binding, true))
        );
        // An unassigned app control stays empty even when it is assigned in common.
        assert_eq!(
            cfg.effective_binding_with_source("app:csp", "fm1/btn.FX"),
            None
        );
        // App profile overriding common -> from_common is false.
        assert_eq!(
            cfg.effective_binding_with_source("app:csp", "fm1/btn.HOME"),
            Some((app_binding, false))
        );
        // Unassigned -> None.
        assert_eq!(
            cfg.effective_binding_with_source("app:csp", "fm1/btn.SEL"),
            None
        );
    }

    #[test]
    fn two_profiles_for_one_app_are_found() {
        let mut cfg = Config::default();
        for (id, app) in [("app:a", "Photoshop"), ("app:b", "Photoshop.exe")] {
            assert!(cfg.check_one_profile_per_app().is_ok());
            cfg.profiles.push(Profile {
                id: id.into(),
                name: id.into(),
                app: Some(app.into()),
                bindings: BTreeMap::new(),
                action_sets: Default::default(),
            });
        }
        assert!(cfg.validate().is_ok());
        assert!(cfg.check_one_profile_per_app().is_err());
    }

    #[test]
    fn profile_for_app_ignores_display_name_when_app_is_set() {
        let mut cfg = Config::default();
        cfg.profiles.push(Profile {
            id: "app:photoshop".into(),
            name: "Finder".into(),
            app: Some("Adobe Photoshop".into()),
            bindings: BTreeMap::new(),
            action_sets: Default::default(),
        });
        assert!(cfg.profile_for_app("Finder").is_none());
        assert_eq!(
            cfg.profile_for_app("Adobe Photoshop")
                .map(|p| p.id.as_str()),
            Some("app:photoshop")
        );
    }

    #[test]
    fn validate_checks_devices_and_open_paths() {
        // Invalid device ID / layout / channel / shift
        let mut dup = Config::default();
        dup.devices.push(dup.devices[0].clone());
        assert!(dup.validate().is_err());

        let mut bad_layout = Config::default();
        bad_layout.devices[0].layout = "unknown-device".into();
        assert!(bad_layout.validate().is_err());

        let mut bad_ch = Config::default();
        bad_ch.devices[0].channel = Some(0);
        assert!(bad_ch.validate().is_err());
        bad_ch.devices[0].channel = Some(17);
        assert!(bad_ch.validate().is_err());

        let mut bad_shift = Config::default();
        bad_shift.devices[0].shift = i32::MAX;
        assert!(bad_shift.validate().is_err());

        // F-01: a unit is one device only; two models may not share one either way.
        let mut units = Config::default();
        units.devices[1].unit = Some("433039383036352E".into());
        assert!(units.validate().is_ok());
        let mut second = units.devices[1].clone();
        second.id = "smc-2".into();
        units.devices.push(second);
        assert!(units.validate().is_err());
        units.devices[2].unit = Some("433132303730362E".into());
        assert!(units.validate().is_ok());
        units.devices[2].unit = Some(" ".into());
        assert!(units.validate().is_err());
        units.devices[2].unit = None;
        units.declined_layouts = vec!["unknown-device".into()];
        assert!(units.validate().is_err());
        units.declined_layouts = vec!["fm1".into()];
        units.declined_units = vec!["x".repeat(crate::midi::UNIT_MAX + 1)];
        assert!(units.validate().is_err());

        // Action::Open requires absolute filesystem path
        assert!(
            validate_action(
                &Action::Open {
                    target: "/Applications/Safari.app".into(),
                    folder: false
                },
                false
            )
            .is_ok()
        );
        assert!(
            validate_action(
                &Action::Open {
                    target: r"C:\Windows\notepad.exe".into(),
                    folder: false
                },
                false
            )
            .is_ok()
        );
        assert!(
            validate_action(
                &Action::Open {
                    target: r"\\server\share\file.txt".into(),
                    folder: false
                },
                false
            )
            .is_ok()
        );
        for bad in [
            "-a",
            "relative/path",
            "https://example.com",
            "file:///etc/passwd",
            "/tmp/\nfoo",
        ] {
            assert!(
                validate_action(
                    &Action::Open {
                        target: bad.into(),
                        folder: false
                    },
                    false
                )
                .is_err(),
                "{bad:?} should be rejected for Action::Open"
            );
        }
    }

    #[test]
    fn mouse_cursor_and_point_round_trip_and_validation() {
        // Legacy v0.1.0 shape (no `at`) loads as Point and passes validation.
        let legacy: Action = serde_json::from_str(
            r#"{"type":"mouse","x":120,"y":340,"button":"right","clicks":1,"restore":true}"#,
        )
        .unwrap();
        validate_action(&legacy, false).unwrap();
        assert!(matches!(
            legacy,
            Action::Mouse {
                at: MouseAt::Point,
                x: Some(120.0),
                y: Some(340.0),
                ..
            }
        ));

        // `restore` of 1.2.0 and before is read over, and gone at the next save.
        assert!(!serde_json::to_string(&legacy).unwrap().contains("restore"));

        // `at: "cursor"` without x/y and with explicit null both load and pass validation.
        let cursor_no_xy: Action =
            serde_json::from_str(r#"{"type":"mouse","at":"cursor","button":"right","clicks":1}"#)
                .unwrap();
        validate_action(&cursor_no_xy, false).unwrap();
        assert!(matches!(
            cursor_no_xy,
            Action::Mouse {
                at: MouseAt::Cursor,
                x: None,
                y: None,
                button: MouseButton::Right,
                clicks: 1,
                display: None,
            }
        ));

        let cursor_null_xy: Action = serde_json::from_str(
            r#"{"type":"mouse","at":"cursor","x":null,"y":null,"button":"left","clicks":2}"#,
        )
        .unwrap();
        validate_action(&cursor_null_xy, false).unwrap();

        // Round-trip serialization of cursor action preserves fields.
        let serialized = serde_json::to_string(&cursor_no_xy).unwrap();
        assert!(serialized.contains(r#""at":"cursor""#));
        let round_tripped: Action = serde_json::from_str(&serialized).unwrap();
        assert_eq!(round_tripped, cursor_no_xy);

        // `at: "point"` without x/y or with null fails validation.
        let point_no_xy: Action =
            serde_json::from_str(r#"{"type":"mouse","at":"point","button":"left","clicks":1}"#)
                .unwrap();
        assert!(validate_action(&point_no_xy, false).is_err());

        // Switching Point (with x/y) -> Cursor -> Point keeps x/y intact and valid.
        let cursor_with_kept_xy: Action = serde_json::from_str(
            r#"{"type":"mouse","at":"cursor","x":100,"y":200,"button":"left","clicks":1,"restore":true}"#,
        )
        .unwrap();
        validate_action(&cursor_with_kept_xy, false).unwrap();
        let kept_json = serde_json::to_string(&cursor_with_kept_xy).unwrap();
        let kept_rt: Action = serde_json::from_str(&kept_json).unwrap();
        assert_eq!(kept_rt, cursor_with_kept_xy);
    }

    #[test]
    fn icon_image_round_trip_and_validation() {
        let valid_id = "0123456789abcdef0123456789abcdef".to_string();
        let b = Binding {
            label: Some("クリスタ".into()),
            icon_image: Some(valid_id.clone()),
            long_icon_image: Some(valid_id.clone()),
            ..Default::default()
        };
        assert!(!b.is_empty());
        validate_binding("fm1/btn.FX", &b).unwrap();

        // Round-trip serialization
        let json = serde_json::to_string(&b).unwrap();
        assert!(json.contains("iconImage"));
        assert!(json.contains("longIconImage"));
        let rt: Binding = serde_json::from_str(&json).unwrap();
        assert_eq!(rt, b);

        // Legacy binding without iconImage loads cleanly
        let legacy: Binding = serde_json::from_str(r#"{"label":"保存","icon":"save"}"#).unwrap();
        assert_eq!(legacy.icon_image, None);
        assert_eq!(legacy.long_icon_image, None);
        validate_binding("fm1/btn.FX", &legacy).unwrap();

        // Reject invalid IDs (path traversal, uppercase, wrong length)
        for bad in ["../secret", "0123456789ABCDEF0123456789ABCDEF", "abc", ""] {
            let b_bad = Binding {
                icon_image: Some(bad.into()),
                ..Default::default()
            };
            assert!(
                validate_binding("fm1/btn.FX", &b_bad).is_err(),
                "should reject {bad:?}"
            );
        }

        // Reject on knobs
        assert!(validate_binding("fm1/knob.KNOB1:cw", &b).is_err());

        // Reject both built-in icon and custom image on the same side
        let both_tap = Binding {
            icon: Some("brush".into()),
            icon_image: Some(valid_id.clone()),
            ..Default::default()
        };
        assert!(validate_binding("fm1/btn.FX", &both_tap).is_err());

        let both_long = Binding {
            long_icon: Some("eraser".into()),
            long_icon_image: Some(valid_id),
            ..Default::default()
        };
        assert!(validate_binding("fm1/btn.FX", &both_long).is_err());
    }

    #[test]
    fn highlight_fields_round_trip_and_validate() {
        let b = Binding {
            label: Some("レイヤーモードカラー".into()),
            highlight: Some("#FF8800".into()),
            highlight_start: Some(7),
            highlight_end: Some(10),
            long_label: Some("レイヤーモードモノクロ".into()),
            long_highlight: Some("#000000".into()),
            long_highlight_start: Some(7),
            long_highlight_end: Some(11),
            ..Default::default()
        };
        validate_binding("fm1/key.54", &b).unwrap();
        let json = serde_json::to_string(&b).unwrap();
        let back: Binding = serde_json::from_str(&json).unwrap();
        assert_eq!(back, b);

        // Older JSON without highlight fields deserializes cleanly with defaults
        let old: Binding = serde_json::from_str(r#"{"label":"保存"}"#).unwrap();
        assert_eq!(old.highlight, None);
        assert_eq!(old.highlight_start, None);
        assert_eq!(old.highlight_end, None);
        assert_eq!(old.long_highlight, None);
        assert_eq!(old.long_highlight_start, None);
        assert_eq!(old.long_highlight_end, None);

        // Legacy JSON containing removed highlightText / highlightBold fields loads without error
        let with_removed: Binding = serde_json::from_str(
            r##"{"label":"レイヤーモードカラー","highlight":"#FF8800","highlightText":"#111111","highlightBold":true,"highlightStart":7,"highlightEnd":10,"longHighlightText":"#FFFFFF","longHighlightBold":true}"##,
        )
        .unwrap();
        validate_binding("fm1/key.54", &with_removed).unwrap();
        assert_eq!(with_removed.highlight.as_deref(), Some("#FF8800"));
        assert_eq!(with_removed.highlight_start, Some(7));
        assert_eq!(with_removed.highlight_end, Some(10));

        // Invalid color strings are rejected
        for bad in ["", "#fff", "FF8800", "#GGGGGG", "#1234567", "red"] {
            let b_bad = Binding {
                highlight: Some(bad.into()),
                ..Default::default()
            };
            assert!(
                validate_binding("fm1/key.54", &b_bad).is_err(),
                "should reject {bad:?}"
            );
        }

        // Invalid highlight ranges (start >= end, end > label len, half-specified, or missing label) are rejected
        for (start, end, lbl) in [
            (Some(2), Some(2), Some("あいう")),
            (Some(3), Some(1), Some("あいう")),
            (Some(0), Some(4), Some("あいう")),
            (Some(0), None, Some("あいう")),
            (None, Some(2), Some("あいう")),
            (Some(0), Some(1), None),
        ] {
            let bad_range = Binding {
                label: lbl.map(String::from),
                highlight: Some("#FF8800".into()),
                highlight_start: start,
                highlight_end: end,
                ..Default::default()
            };
            assert!(
                validate_binding("fm1/key.54", &bad_range).is_err(),
                "should reject range ({start:?}, {end:?}) for {lbl:?}"
            );
        }

        // Knobs allow tap highlight (with range) but reject long-press highlight fields
        let knob_ok = Binding {
            label: Some("ブラシ大".into()),
            highlight: Some("#FF8800".into()),
            highlight_start: Some(3),
            highlight_end: Some(4),
            ..Default::default()
        };
        validate_binding("fm1/knob.KNOB1:cw", &knob_ok).unwrap();
        let knob_bad = Binding {
            long_highlight_start: Some(0),
            long_highlight_end: Some(1),
            ..Default::default()
        };
        assert!(validate_binding("fm1/knob.KNOB1:cw", &knob_bad).is_err());
    }

    #[test]
    fn load_keeps_brackets_in_titles() {
        let dir = std::env::temp_dir().join(format!("patty-brackets-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("config.json");
        let mut cfg = Config::default();
        let titles = [
            Binding {
                label: Some("[テスト]".into()),
                ..Default::default()
            },
            // Highlighted as a whole: nothing is cut out of the title.
            Binding {
                label: Some("色[モノクロ]切替".into()),
                highlight: Some("#000000".into()),
                ..Default::default()
            },
            Binding {
                label: Some("[A]テスト".into()),
                highlight: Some("#808080".into()),
                highlight_start: Some(3),
                highlight_end: Some(6),
                ..Default::default()
            },
        ];
        for (b, key) in titles.into_iter().zip(["54", "56", "58"]) {
            cfg.profiles[0].bindings.insert(format!("fm1/key.{key}"), b);
        }
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path).unwrap(), cfg);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn device_color_round_trips_and_accepts_missing_or_unknown() {
        let mut cfg = Config::default();
        cfg.devices[0].color = Some("white-mint".into());
        cfg.validate().unwrap();
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains(r#""color":"white-mint""#));
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.devices[0].color.as_deref(), Some("white-mint"));

        // Older device JSON without color deserializes to None
        let old: Instance =
            serde_json::from_str(r#"{"id":"fm1","layout":"fm1","name":"FM-1","shift":0}"#).unwrap();
        assert_eq!(old.color, None);

        // Unknown colour IDs are still valid in config (UI falls back to default)
        let mut unk = Config::default();
        unk.devices[0].color = Some("future-color".into());
        unk.validate().unwrap();
    }

    #[test]
    fn url_action_round_trips_and_validates_strictly() {
        let dir = std::env::temp_dir().join(format!("patty-url-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        let yt_watch = "https://www.youtube.com/watch?v=abc&t=83s#chapter-2";
        let yt_short = "https://youtu.be/abc?t=83";
        let http_upper = "HTTP://Example.COM:8080/a?b=1&c=2#top";
        for ok in [yt_watch, yt_short, http_upper, "https://[::1]:3000/test"] {
            assert!(
                validate_action(&Action::Url { url: ok.into() }, false).is_ok(),
                "{ok:?} should be accepted"
            );
        }

        // Save and reload preserves exact URL string (including ?, &, #) and JSON shape
        let mut cfg = Config::default();
        cfg.profiles[0].bindings.insert(
            "fm1/key.54".into(),
            Binding {
                press: Some(Action::Url {
                    url: yt_watch.into(),
                }),
                long_press: Some(Action::Sequence {
                    steps: vec![Action::Url {
                        url: yt_short.into(),
                    }],
                }),
                ..Default::default()
            },
        );
        save(&path, &cfg).unwrap();
        let raw_json = fs::read_to_string(&path).unwrap();
        assert!(raw_json.contains(r#""type": "url""#) || raw_json.contains(r#""type":"url""#));
        let loaded = load(&path).unwrap();
        assert_eq!(
            loaded.profiles[0].bindings["fm1/key.54"].press,
            Some(Action::Url {
                url: yt_watch.into()
            })
        );
        assert_eq!(
            loaded.profiles[0].bindings["fm1/key.54"].long_press,
            Some(Action::Sequence {
                steps: vec![Action::Url {
                    url: yt_short.into()
                }]
            })
        );

        // Rejected URLs
        let too_long = format!("https://example.com/{}", "a".repeat(URL_MAX));
        let bad_urls = [
            "",
            "   ",
            "youtube.com/watch?v=abc",
            "https://",
            "https:///path",
            "https://?t=83",
            "https://:8080/path",
            "https://user:pass@example.com/",
            "https://user@example.com/",
            "https://example.com/with space",
            " https://example.com/",
            "https://example.com/\n",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "mailto:test@example.com",
            "spotify:track:123",
            "https://.../path",
            too_long.as_str(),
        ];
        for bad in bad_urls {
            assert!(
                validate_action(&Action::Url { url: bad.into() }, false).is_err(),
                "{bad:?} should be rejected for Action::Url"
            );
            assert!(
                crate::sender::open_url(bad).is_err(),
                "{bad:?} should be rejected right before open_url"
            );
        }

        // Action::Open still rejects URLs as before
        assert!(
            validate_action(
                &Action::Open {
                    target: yt_watch.into(),
                    folder: false
                },
                false
            )
            .is_err()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn music_action_round_trips_and_validates() {
        let apple = Action::Music {
            service: MusicService::AppleMusic,
            kind: MusicKind::Track,
            id: "FA397C5A1F0E0805".into(),
            name: "魔法の扉".into(),
            artist: "a.s.a.".into(),
        };
        let json = serde_json::to_string(&apple).unwrap();
        assert!(
            json.contains(r#""type":"music","service":"appleMusic""#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), apple);
        assert!(validate_action(&apple, false).is_ok());
        assert!(validate_action(&apple, true).is_err());

        let spotify: Action = serde_json::from_str(
            r#"{"type":"music","service":"spotify","id":"4cOdK2wGLETKBW3PvgPWqT"}"#,
        )
        .unwrap();
        assert!(validate_action(&spotify, false).is_ok());

        let album: Action = serde_json::from_str(
            r#"{"type":"music","service":"spotify","kind":"album","id":"4cOdK2wGLETKBW3PvgPWqT"}"#,
        )
        .unwrap();
        assert!(validate_action(&album, false).is_ok());
        assert!(
            serde_json::to_string(&album)
                .unwrap()
                .contains(r#""kind":"album""#)
        );

        use MusicService::{AppleMusic, Spotify};
        let id = "FA397C5A1F0E0805";
        assert!(validate_music(AppleMusic, MusicKind::Playlist, id, "x", "").is_ok());
        assert!(validate_music(AppleMusic, MusicKind::Album, id, "x", "").is_err());
        let long = "a".repeat(MUSIC_TEXT_MAX + 1);
        for (service, id, name) in [
            (AppleMusic, "FA397C5A1F0E0805", ""),
            (AppleMusic, "FA397C5A1F0E080", "x"),
            (AppleMusic, "FA397C5A1F0E080Z", "x"),
            (AppleMusic, "FA397C5A1F0E0805", "x\ny"),
            (AppleMusic, "FA397C5A1F0E0805", long.as_str()),
            (Spotify, "spotify:track:4cOdK2wGLETKBW3PvgPWqT", ""),
            (Spotify, "4cOdK2wGLETKBW3PvgPWq-", ""),
            (Spotify, "", ""),
        ] {
            assert!(
                validate_music(service, MusicKind::Track, id, name, "").is_err(),
                "{id:?} {name:?}"
            );
        }
    }

    #[test]
    fn media_action_round_trips() {
        for (key, name) in [
            (MediaKey::PlayPause, "playPause"),
            (MediaKey::Next, "next"),
            (MediaKey::Previous, "previous"),
            (MediaKey::Shuffle, "shuffle"),
            (MediaKey::Repeat, "repeat"),
            (MediaKey::VolumeUp, "volumeUp"),
            (MediaKey::VolumeDown, "volumeDown"),
            (MediaKey::Mute, "mute"),
        ] {
            let action = Action::Media { key };
            let json = serde_json::to_string(&action).unwrap();
            assert_eq!(json, format!(r#"{{"type":"media","key":"{name}"}}"#));
            assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), action);
            assert!(validate_action(&action, false).is_ok());
            assert!(validate_action(&action, true).is_err());
        }
        assert!(serde_json::from_str::<Action>(r#"{"type":"media","key":"eject"}"#).is_err());
    }

    #[test]
    fn sounds_are_kept_by_their_id_and_match_the_page() {
        let page = include_str!("../../src/js/sounds.js");
        let ids: Vec<&str> = page
            .split("{ id: '")
            .skip(1)
            .filter_map(|rest| rest.split('\'').next())
            .collect();
        assert_eq!(ids.len(), 10);
        for id in ids {
            let action = Action::Sound { id: id.into() };
            let json = serde_json::to_string(&action).unwrap();
            assert_eq!(json, format!(r#"{{"type":"sound","id":"{id}"}}"#));
            assert!(validate_action(&action, false).is_ok(), "{id}");
            assert!(validate_action(&action, true).is_err());
        }
        assert!(validate_action(&Action::Sound { id: "moo".into() }, false).is_err());
    }

    #[test]
    fn presets_survive_a_version_that_does_not_know_them() {
        let dir = std::env::temp_dir().join(format!("patty-presets-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut cfg = Config::default();
        let plain = serde_json::to_string(&cfg).unwrap();
        assert!(!plain.contains("actionSets") && !plain.contains("setsInUse"));
        let b = Binding {
            label: Some("a".into()),
            ..Default::default()
        };
        for key in ["@right:fm1/btn.FX", "@right:smc-1/pad.1"] {
            cfg.profiles[0].bindings.insert(key.into(), b.clone());
            let device = device_of(split_preset(key).0).to_string();
            let sets = cfg.profiles[0].action_sets.entry(device).or_default();
            sets.on.insert(Preset::Right);
        }
        let picked = [("smc-1".to_string(), Preset::Right)].into();
        cfg.sets_in_use.insert(COMMON_PROFILE.into(), picked);
        let mut json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(
            json["profiles"][0]["actionSets"]["fm1"],
            serde_json::json!({"on": ["right"]})
        );
        fs::write(&path, json.to_string()).unwrap();
        assert_eq!(load(&path).unwrap(), cfg);
        json["profiles"][0]
            .as_object_mut()
            .unwrap()
            .remove("actionSets");
        json.as_object_mut().unwrap().remove("setsInUse");
        cfg.sets_in_use.clear();
        fs::write(&path, json.to_string()).unwrap();
        assert_eq!(load(&path).unwrap(), cfg);

        // Turned off by the user: it is kept, and the one that is on is used.
        let sets = cfg.profiles[0].action_sets.get_mut("fm1").unwrap();
        sets.off = std::mem::take(&mut sets.on);
        sets.names.insert("right".into(), "カラー".into());
        fs::write(&path, serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(load(&path).unwrap(), cfg);
        assert_eq!(cfg.profiles[0].preset("fm1"), None);
        fs::remove_dir_all(&dir).ok();
    }

    /// Written by 1.2.0, with all that it can have.
    const WITH_SETS: &str = r#"{
        "format": "padkey-config", "version": 1,
        "devices": [
            {"id": "fm1", "layout": "fm1", "name": "FM-1"},
            {"id": "smc-1", "layout": "smc-pad-pocket", "name": "SMC-PAD Pocket 1"}
        ],
        "profiles": [
            {"id": "common", "name": "共通プロファイル",
             "bindings": {
                "fm1/btn.FX": {"label": "Top"},
                "@left:fm1/btn.FX": {"label": "Left"},
                "@right:fm1/btn.FX": {"label": "Right"},
                "smc-1/pad.1": {"label": "1"},
                "@top:smc-1/pad.1": {"label": "2"},
                "@right:smc-1/pad.1": {"label": "3"}
             },
             "actionSets": {
                "fm1": {"on": ["left"], "off": ["right"], "home": "top", "names": {"left": "カラー"}},
                "smc-1": {"on": ["top", "right"], "names": {"default": "線画", "top": "仕上げ"}}
             }}
        ],
        "setsInUse": {"common": {"smc-1": "right"}}
    }"#;

    #[test]
    fn the_presets_that_are_not_used_stay_in_the_settings() {
        let dir = std::env::temp_dir().join(format!("patty-kept-sets-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let of = |json: &serde_json::Value| {
            let p = &json["profiles"][0];
            [&p["bindings"], &p["actionSets"], &json["setsInUse"]].map(Clone::clone)
        };
        let written: serde_json::Value = serde_json::from_str(WITH_SETS).unwrap();
        fs::write(&path, WITH_SETS).unwrap();
        let mut cfg = load(&path).unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.profiles[0].preset("fm1"), None);
        assert_eq!(cfg.profiles[0].preset("smc-1"), None);
        // Opened, changed and saved, again and again.
        for label in ["a", "b"] {
            cfg.profiles[0].bindings.insert(
                "fm1/btn.SEL".into(),
                Binding {
                    label: Some(label.into()),
                    ..Default::default()
                },
            );
            cfg.tidy_sets();
            save(&path, &cfg).unwrap();
            cfg = load(&path).unwrap();
        }
        cfg.profiles[0].bindings.remove("fm1/btn.SEL");
        save(&path, &cfg).unwrap();
        let saved = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(of(&saved), of(&written));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_first_preset_has_a_side_of_its_own() {
        let (l, t) = (Preset::Left, Preset::Top);
        let mut p = Config::default().profiles.remove(0);
        assert_eq!(p.preset("fm1"), None);
        let sets = p.action_sets.entry("fm1".into()).or_default();
        sets.home = Some(l);
        sets.on.insert(t);
        p.find_presets();
        assert_eq!(p.action_sets["fm1"].home, Some(l));
        assert_eq!(p.preset("fm1"), Some(t));

        // Saved by a version that drops the side: the one made for the top keeps it.
        p.action_sets.get_mut("fm1").unwrap().home = None;
        p.find_presets();
        assert_eq!(p.action_sets["fm1"].home, Some(l));
        assert!(p.action_sets["fm1"].on.contains(&t));

        // Never without a side, whatever the file says. The first one of the others is always 1.
        for device in ["fm1", "smc-1"] {
            let sets = p.action_sets.entry(device.into()).or_default();
            sets.on.extend(Preset::ALL);
        }
        p.find_presets();
        assert_eq!(p.action_sets["fm1"].home, Some(t));
        assert_eq!(p.action_sets["smc-1"].home, None);
        assert_eq!(p.preset("fm1"), None);
        assert_eq!(p.preset("smc-1"), None);
    }

    #[test]
    fn on_and_off_at_once_is_off() {
        let (t, r) = (Preset::Top, Preset::Right);
        let mut p = Config::default().profiles.remove(0);
        let sets = p.action_sets.entry("smc-1".into()).or_default();
        sets.on.extend([t, r]);
        sets.off.insert(t);
        p.find_presets();
        assert!(!p.action_sets["smc-1"].is_on("smc-1", t));
        assert!(p.action_sets["smc-1"].is_on("smc-1", r));
    }

    #[test]
    fn one_preset_is_used_the_nearest_that_is_on() {
        let (l, t, r) = (Preset::Left, Preset::Top, Preset::Right);
        let mut p = Config::default().profiles.remove(0);
        let mut used = |device: &str, home, on: &[Preset], off: &[Preset]| {
            let sets = ActionSets {
                on: on.iter().copied().collect(),
                off: off.iter().copied().collect(),
                home,
                ..Default::default()
            };
            p.action_sets.insert(device.into(), sets);
            p.find_presets();
            p.preset(device)
        };
        // The same cases as in preset.test.mjs. `None` is the first one.
        assert_eq!(used("fm1", None, &[l, r], &[]), None);
        assert_eq!(used("fm1", Some(l), &[t, r], &[]), Some(t));
        assert_eq!(used("fm1", Some(l), &[r], &[]), None);
        assert_eq!(used("fm1", Some(l), &[r], &[l, t]), Some(r));
        assert_eq!(used("fm1-2", None, &[l], &[t]), Some(l));
        assert_eq!(used("smc-1", None, &[t, r], &[]), None);
        assert_eq!(used("smc-1", None, &[t, r], &[l]), Some(t));
        assert_eq!(used("smc-1", None, &[r], &[l, t]), Some(r));
        // Never all of them off, whatever the file says.
        assert_eq!(used("fm1", Some(l), &[], &[l, t]), None);
        assert_eq!(used("smc-1", None, &[], &[l, r]), None);
    }

    #[test]
    fn keys_name_their_preset() {
        assert_eq!(key_in(None, "fm1/btn.FX"), "fm1/btn.FX");
        // Only the first slash: a control can have one in its name.
        let key = key_in(Some(Preset::Left), "fm1/btn.PLAY/STOP");
        assert_eq!(key, "@left:fm1/btn.PLAY/STOP");
        assert_eq!(
            split_preset(&key),
            ("fm1/btn.PLAY/STOP", Some(Preset::Left))
        );
        assert_eq!(device_of(split_preset(&key).0), "fm1");
        assert!(is_fm1("fm1") && is_fm1("fm1-x") && !is_fm1("smc-1"));
    }

    #[test]
    fn load_ignores_obsolete_session_state() {
        let dir = std::env::temp_dir().join(format!("patty-legacy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let expected = Config {
            long_press_ms: 480,
            ..Config::default()
        };
        let mut value = serde_json::to_value(&expected).unwrap();
        let old: serde_json::Value =
            serde_json::from_str(include_str!("../tests/legacy-state.json")).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .extend(old.as_object().unwrap().clone());
        fs::write(&path, value.to_string()).unwrap();
        assert_eq!(load(&path).unwrap(), expected);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
