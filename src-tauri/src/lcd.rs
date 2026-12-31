//! The screen of an FM-1 with the firmware that takes pictures: what it shows and how bright it is.
//!
//! The tick thread draws. A thread here sends the rows that differ from what the device has, one at
//! a time, so that keys and the windows never wait for it. The device forgets its picture with its
//! power and cannot tell that the computer went away, so everything is sent again for every
//! connection, and it is made dark when the displays of the computer go off, before it sleeps, and
//! before the app ends. The lights of its buttons go the same way.

mod device;
pub mod draw;
pub(crate) mod led;

use crate::i18n::t;
use crate::tf;
#[cfg(target_os = "macos")]
pub use device::music_changed;
pub use device::{Board, board};

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use midir::{MidiOutput, MidiOutputConnection};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::midi::PortInfo;
use crate::runtime::Shared;

const SIZE: usize = 240;
const ROW: usize = SIZE * 2;
const FRAME: usize = SIZE * ROW;
const CMD_ROW: u8 = 0x16;
const CMD_LIGHT: u8 = 0x17;
/// 0, 1 and 2 are 100, 50 and 25%.
const CMD_MASTER: u8 = 0x1A;
/// What the MASTER knob sends (channel 1), and what is answered when its place is asked for.
pub const MASTER_CONTROLLER: u8 = 102;
const DIMMEST: u8 = 2;
/// Sent as a brightness: the screen goes off at once, and comes on with any other. Firmware that
/// cannot do that refuses it.
const OFF: u8 = 3;
const DONE: [u8; 8] = [0x00, 0x59, 0x00, 0x01, 0x00, 0x00, 0x00, 0xFF];
const REFUSED: [u8; 8] = [0x00, 0x59, 0x00, 0x01, 0x00, 0x00, 0x01, 0xFE];
/// Asks for the name and version of the firmware, as the maker's updater does. It starts nothing:
/// an update begins with another message.
const ASK_FIRMWARE: [u8; 10] = [0xF0, 0x00, 0x32, 0x45, 0x00, 0x00, 0x00, 0x40, 0x7F, 0xF7];
const FIRMWARE_ASKS: usize = 2;
/// Ours that lack something this Patty uses. Listed, not compared: 006 is newer than 051.
/// When a newer one is recommended, those before it go here.
const OLD_FIRMWARE: [&str; 3] = ["FM-1_051", "FM-1_006", "FM-1_213"];
/// The maker's V13, V14 and V15. Ours can be written over them.
const STOCK_FIRMWARE: [&str; 3] = ["FM-1_009", "FM-1_014", "FM-1_015"];
/// The maker's V16. Ours must not be written over it.
const UNSUPPORTED_FIRMWARE: [&str; 1] = ["FM-1_016"];
const REPLY_WAIT: Duration = Duration::from_millis(500);
/// A device that woke up late answers both times it was asked for its firmware.
const SECOND_ANSWER: Duration = Duration::from_secs(2);
/// No answer for this long after one that was late: no more are coming.
const QUIET: Duration = Duration::from_millis(60);
const PROBE_WAIT: Duration = Duration::from_secs(1);
/// The first question after connecting can go unanswered.
const PROBES: usize = 3;
/// How often the lights are asked for before the firmware counts as one without them.
const LED_PROBES: usize = 3;
const TRIES: usize = 5;
const RETRY_WAIT: Duration = Duration::from_secs(5);
/// How often a device that says nothing is asked again, each time after a longer wait.
const ROUNDS: u32 = 4;
/// Something else is talking to the device, such as the tool that writes its firmware.
const HANDS_OFF: Duration = Duration::from_secs(60);
/// After the app in front changed: macOS tells it before `frontmost_app` sees it (see float.rs).
const FRONT_SETTLE: Duration = Duration::from_millis(200);
/// A little after the minute has turned, so that the clock of the page has turned too.
const AFTER_MINUTE: Duration = Duration::from_millis(50);
/// About 0.7 s is needed for a whole picture.
const DARK_WAIT: Duration = Duration::from_millis(2500);
const STORE_MAX: usize = 1024 * 1024;

/// Crops the middle as on the display and packs only the resulting square.
pub(crate) fn import_picture(encoded: &str) -> Result<String, String> {
    use crate::icons::{
        IMAGE_MAX_BYTES, base64_decode, base64_encode, decode_picked_image, image_too_large,
    };
    use image::{DynamicImage, ImageFormat, codecs::jpeg::JpegEncoder, imageops::FilterType};
    use std::io::Cursor;

    if encoded.len() > IMAGE_MAX_BYTES.div_ceil(3) * 4 {
        return Err(image_too_large());
    }
    let img = decode_picked_image(&base64_decode(encoded)?)?;
    let side = img.width().min(img.height());
    let square = img
        .crop_imm(
            (img.width() - side) / 2,
            (img.height() - side) / 2,
            side,
            side,
        )
        .resize_exact(SIZE as u32, SIZE as u32, FilterType::Lanczos3)
        .into_rgba8();
    let mut black =
        image::RgbaImage::from_pixel(SIZE as u32, SIZE as u32, image::Rgba([0, 0, 0, 255]));
    image::imageops::overlay(&mut black, &square, 0, 0);
    let img = DynamicImage::ImageRgba8(black);
    let mut bytes = Vec::new();
    let failed = |e| tf!("ディスプレイ用の画像に変換できませんでした: {e}"; e = e);
    img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(failed)?;
    let png = base64_encode(&bytes);
    if png.len() + "data:image/png;base64,".len() <= 100_000 {
        return Ok(format!("data:image/png;base64,{png}"));
    }
    bytes.clear();
    JpegEncoder::new_with_quality(&mut bytes, 95)
        .encode_image(&DynamicImage::ImageRgb8(img.into_rgb8()))
        .map_err(failed)?;
    Ok(format!("data:image/jpeg;base64,{}", base64_encode(&bytes)))
}

// ---------- the messages ----------

/// The bytes as one row of bits, lowest first, cut into sevens.
fn pack7(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity((data.len() * 8).div_ceil(7));
    let (mut bits, mut count) = (0_u32, 0);
    for byte in data {
        bits |= u32::from(*byte) << count;
        count += 8;
        while count >= 7 {
            out.push((bits & 0x7F) as u8);
            bits >>= 7;
            count -= 7;
        }
    }
    if count > 0 {
        out.push(bits as u8);
    }
    out
}

fn unpack7(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 7 / 8);
    let (mut bits, mut count) = (0_u32, 0);
    for byte in data {
        bits |= u32::from(byte & 0x7F) << count;
        count += 7;
        if count >= 8 {
            out.push(bits as u8);
            bits >>= 8;
            count -= 8;
        }
    }
    out
}

fn message(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let length = (payload.len() as u32).to_le_bytes();
    let sum = payload.iter().fold(0_u8, |sum, b| sum.wrapping_add(*b));
    let mut body = vec![0x00, 0x59, cmd, length[0], length[1], length[2]];
    body.extend_from_slice(payload);
    body.push(!sum);
    let mut out = vec![0xF0];
    out.extend(pack7(&body));
    out.push(0xF7);
    out
}

/// Whether the device did what it was asked; None for a message that is no such answer.
fn answer(sysex: &[u8]) -> Option<bool> {
    let body = unpack7(sysex.strip_prefix(&[0xF0])?.strip_suffix(&[0xF7])?);
    if body == DONE {
        Some(true)
    } else if body == REFUSED {
        Some(false)
    } else {
        None
    }
}

/// The name and version in the answer to `ASK_FIRMWARE`, such as "FM-1_006". Its checksum is not
/// looked at: firmware whose version was changed can answer with the old one.
fn firmware_name(sysex: &[u8]) -> Option<String> {
    let body = unpack7(sysex.strip_prefix(&[0xF0])?.strip_suffix(&[0xF7])?);
    let name = body
        .strip_prefix(&[0x00, 0x59, 0x11, 27, 0, 0])?
        .get(..25)?;
    let name = name.split(|b| *b == 0).next()?;
    (!name.is_empty() && name.iter().all(u8::is_ascii_graphic))
        .then(|| String::from_utf8_lossy(name).into_owned())
}

/// What the user should know about the firmware of the connected FM-1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FirmwareNotice {
    Old,
    Stock,
    Unsupported,
}

/// None when all is well, and for firmware that is not known. Numbers can be used by others too,
/// so one that takes pictures is never told to be the maker's.
fn firmware_notice(name: &str, supported: bool) -> Option<FirmwareNotice> {
    if OLD_FIRMWARE.contains(&name) {
        Some(FirmwareNotice::Old)
    } else if supported {
        None
    } else if STOCK_FIRMWARE.contains(&name) {
        Some(FirmwareNotice::Stock)
    } else if UNSUPPORTED_FIRMWARE.contains(&name) {
        Some(FirmwareNotice::Unsupported)
    } else {
        None
    }
}

/// The port of an FM-1 in use. One that waits for new firmware has another name and is left alone.
pub fn is_screen_port(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("fm-1") && !name.contains("ota")
}

// ---------- what to send next ----------

#[derive(Clone, Debug, PartialEq)]
struct Picture {
    /// RGB565, high byte first, from the top left.
    pixels: Arc<Vec<u8>>,
    light: u8,
}

impl Picture {
    fn dark() -> Self {
        static BLACK: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
        Picture {
            pixels: BLACK.get_or_init(|| Arc::new(vec![0; FRAME])).clone(),
            light: OFF,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Job {
    Light(u8),
    Leds(led::Rows),
    Row(usize, Vec<u8>),
}

impl Job {
    fn parts(&self) -> (u8, Vec<u8>) {
        match self {
            Job::Light(value) => (CMD_LIGHT, vec![*value]),
            Job::Leds(rows) => (led::CMD, rows.to_vec()),
            Job::Row(y, pixels) => {
                let mut payload = vec![*y as u8, 0];
                payload.extend_from_slice(pixels);
                (CMD_ROW, payload)
            }
        }
    }
}

/// What the device is known to show; None where it is not known.
struct Screen {
    rows: Vec<Option<Vec<u8>>>,
    light: Option<u8>,
    leds: Option<led::Rows>,
    next: usize,
    /// It refused to go off, so it has to be made black.
    stays_on: bool,
}

impl Screen {
    fn new() -> Self {
        Screen {
            rows: vec![None; SIZE],
            light: None,
            leds: None,
            next: 0,
            stays_on: false,
        }
    }

    /// The brightness first, as there may be no time for the rest, and the lights, which answer to a
    /// key. Then the next row that differs, going on from the last one so that a picture that keeps
    /// changing still gets to its end. `leds` is None for a device that does not take them.
    fn job(&self, wanted: &Picture, leds: Option<led::Rows>) -> Option<Job> {
        let light = if wanted.light == OFF && self.stays_on {
            DIMMEST
        } else {
            wanted.light
        };
        if self.light != Some(light) {
            return Some(Job::Light(light));
        }
        if let Some(leds) = leds
            && self.leds != Some(leds)
        {
            return Some(Job::Leds(leds));
        }
        if light == OFF {
            return None;
        }
        (0..SIZE).map(|i| (self.next + i) % SIZE).find_map(|y| {
            let row = &wanted.pixels[y * ROW..(y + 1) * ROW];
            (self.rows[y].as_deref() != Some(row)).then(|| Job::Row(y, row.to_vec()))
        })
    }

    /// Before it is sent: when no answer comes it may have been done all the same.
    fn forget(&mut self, job: &Job) {
        match job {
            Job::Light(_) => self.light = None,
            Job::Leds(_) => self.leds = None,
            Job::Row(y, _) => self.rows[*y] = None,
        }
    }

    fn sent(&mut self, job: Job) {
        match job {
            Job::Light(value) => self.light = Some(value),
            Job::Leds(rows) => self.leds = Some(rows),
            Job::Row(y, pixels) => {
                self.rows[y] = Some(pixels);
                self.next = (y + 1) % SIZE;
            }
        }
    }
}

// ---------- the thread that sends ----------

#[derive(Default)]
struct State {
    port: Option<PortInfo>,
    /// Goes up with every connection; what was known of the device is over then.
    connection: u64,
    reply: Option<bool>,
    hands_off: Option<Instant>,
    picture: Option<Picture>,
    dark: bool,
    /// Nothing is left to send.
    settled: bool,
    /// Whether the connected device takes pictures; None until it has been asked.
    supported: Option<bool>,
    /// The firmware was asked for and has not answered yet. An answer nobody here asked for is for
    /// something else that talks to the device.
    asked_firmware: bool,
    /// Until then another answer is for a question of ours that was asked twice.
    second_answer: Option<Instant>,
    firmware: Option<String>,
    led_mode: led::Mode,
    held: led::Held,
    /// Whether the connected device takes the lights of its buttons; None until it has been asked.
    leds: Option<bool>,
    /// Whether the connected device tells where its MASTER knob is; None until it has been asked.
    master: Option<bool>,
}

struct Lcd {
    app: AppHandle,
    state: Mutex<State>,
    changed: Condvar,
    store: Mutex<Store>,
    path: PathBuf,
    board: Mutex<Option<(Arc<draw::Canvas>, device::Marks)>>,
}

static LCD: OnceLock<Lcd> = OnceLock::new();

impl Lcd {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn update(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>, time: Duration) -> MutexGuard<'a, State> {
        self.changed
            .wait_timeout(state, time)
            .unwrap_or_else(|p| p.into_inner())
            .0
    }

    fn work(&self) {
        // A connection whose device does not take pictures.
        let mut given_up = None;
        // The connection whose device did not answer, and how many times in a row.
        let mut silent = (0, 0);
        loop {
            let (port, connection, dark) = {
                let mut state = self.lock();
                loop {
                    let held = hold(&mut state);
                    match &state.port {
                        Some(port) if given_up != Some(state.connection) && held.is_none() => {
                            break (port.clone(), state.connection, state.dark);
                        }
                        _ => state = self.wait(state, held.unwrap_or(HANDS_OFF)),
                    }
                }
            };
            if silent.0 != connection {
                silent = (connection, 0);
            }
            match open(&port) {
                Ok(mut out) => match self.probe_all(&mut out, connection) {
                    Some(true) => {
                        silent.1 = 0;
                        self.tell(connection, true);
                        self.let_late_answers_pass(connection);
                        self.send_all(&mut out, connection);
                    }
                    // One that took pictures before will again.
                    Some(false) if self.lock().supported != Some(true) => {
                        silent.1 += 1;
                        self.tell(connection, false);
                        if silent.1 >= ROUNDS {
                            given_up = Some(connection);
                            continue;
                        }
                    }
                    Some(false) => {}
                    None => continue,
                },
                Err(e) => eprintln!("Patty: could not open the screen of {:?}: {e}", port.name),
            }
            // It stopped answering, or could not be opened.
            let end = Instant::now() + RETRY_WAIT * 2_u32.pow(silent.1);
            let mut state = self.lock();
            // Asked to be dark since it was opened there is no time to wait: it may be answering again.
            while state.connection == connection && state.dark == dark && Instant::now() < end {
                state = self.wait(state, end.saturating_duration_since(Instant::now()));
            }
        }
    }

    /// The firmware that takes pictures refuses one without any pixels; others say nothing.
    /// None when the connection is over, or left to something else.
    fn probe(&self, out: &mut MidiOutputConnection, connection: u64) -> Option<bool> {
        for _ in 0..PROBES {
            match self.ask(out, connection, CMD_ROW, &[], PROBE_WAIT) {
                Ok(Some(_)) => return Some(true),
                Ok(None) => {}
                Err(Over) => return None,
            }
        }
        Some(false)
    }

    /// `probe`, and which firmware it is.
    fn probe_all(&self, out: &mut MidiOutputConnection, connection: u64) -> Option<bool> {
        let supported = self.probe(out, connection)?;
        self.ask_firmware(out, connection).ok()?;
        Some(supported)
    }

    /// Asks once for every connection, and again when there was no answer.
    fn ask_firmware(&self, out: &mut MidiOutputConnection, connection: u64) -> Result<(), Over> {
        for _ in 0..FIRMWARE_ASKS {
            {
                let mut state = self.lock();
                if state.connection != connection || hold(&mut state).is_some() {
                    return Err(Over);
                }
                if state.firmware.is_some() {
                    return Ok(());
                }
                state.asked_firmware = true;
                state.second_answer = Some(Instant::now() + SECOND_ANSWER);
            }
            if let Err(e) = out.send(&ASK_FIRMWARE) {
                eprintln!("Patty: could not ask for the firmware: {e}");
            }
            let end = Instant::now() + REPLY_WAIT;
            let mut state = self.lock();
            while state.connection == connection && state.firmware.is_none() {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                state = self.wait(state, left);
            }
            if state.connection == connection
                && let Some(name) = state.firmware.clone()
            {
                drop(state);
                crate::diag_log(&format!("fm1_firmware={name}"));
                self.emit_status();
                return Ok(());
            }
        }
        Ok(())
    }

    /// Only once it is known whether the device takes pictures.
    fn firmware_notice(&self) -> Option<(FirmwareNotice, String)> {
        let state = self.lock();
        let name = state.firmware.as_deref()?;
        Some((firmware_notice(name, state.supported?)?, name.to_owned()))
    }

    /// Returns when the connection is over or the device stops answering.
    fn send_all(&self, out: &mut MidiOutputConnection, connection: u64) {
        let mut screen = Screen::new();
        // While dark there is time to ask for the lights only once.
        let mut asked_dark = false;
        // For the log: how well the last picture went over.
        let (mut sent, mut again, mut began) = (0, 0, Instant::now());
        loop {
            let (job, dark) = {
                let mut state = self.lock();
                loop {
                    if state.connection != connection {
                        return;
                    }
                    // Also lets go of the port: on Windows only one program can have it open.
                    if hold(&mut state).is_some() {
                        return;
                    }
                    let wanted = if state.dark {
                        Some(Picture::dark())
                    } else {
                        state.picture.clone()
                    };
                    let leds = (state.leds == Some(true)).then(|| {
                        if state.dark {
                            led::OFF
                        } else {
                            led::rows(state.led_mode, state.held)
                        }
                    });
                    let drawn = wanted.is_some();
                    let job = wanted.and_then(|wanted| screen.job(&wanted, leds));
                    match job {
                        Some(job) => {
                            state.settled = false;
                            break (Some(job), state.dark);
                        }
                        // After the picture, which a device without lights would keep waiting.
                        None if drawn && state.leds.is_none() && !(state.dark && asked_dark) => {
                            state.settled = false;
                            break (None, state.dark);
                        }
                        // Only firmware that has the lights can have this too.
                        None if drawn
                            && !state.dark
                            && state.leds == Some(true)
                            && state.master.is_none() =>
                        {
                            state.settled = false;
                            break (None, false);
                        }
                        None => {
                            if sent > SIZE || again > 0 {
                                crate::diag_log(&format!(
                                    "lcd_sent messages={sent} again={again} ms={}",
                                    began.elapsed().as_millis()
                                ));
                            }
                            (sent, again) = (0, 0);
                            if !state.settled {
                                state.settled = true;
                                self.changed.notify_all();
                            }
                        }
                    }
                    state = self.wait(state, HANDS_OFF);
                }
            };
            let Some(job) = job else {
                asked_dark |= dark;
                let asked = if self.lock().leds.is_none() {
                    self.probe_leds(out, connection, dark)
                } else {
                    self.ask_master(out, connection)
                };
                if asked.is_err() {
                    return;
                }
                continue;
            };
            if sent == 0 {
                began = Instant::now();
            }
            sent += 1;
            if !dark {
                // It may have been too busy the last time.
                screen.stays_on = false;
            }
            screen.forget(&job);
            let (cmd, payload) = job.parts();
            let mut done = false;
            let before = again;
            for _ in 0..TRIES {
                match self.ask(out, connection, cmd, &payload, REPLY_WAIT) {
                    Ok(Some(true)) => {
                        done = true;
                        break;
                    }
                    Ok(Some(false)) if matches!(job, Job::Light(OFF)) => {
                        screen.stays_on = true;
                        break;
                    }
                    Ok(_) => again += 1,
                    Err(Over) => return,
                }
                // There may be little time to get dark: that comes before this row.
                if self.lock().dark != dark {
                    break;
                }
            }
            // An answer has no number: a late one would pass for that of the next row.
            if again > before {
                self.let_late_answers_pass(connection);
            }
            if !done
                && (screen.stays_on && matches!(job, Job::Light(OFF)) || self.lock().dark != dark)
            {
                continue;
            }
            if !done {
                crate::diag_log("lcd_no_answer");
                return;
            }
            screen.sent(job);
        }
    }

    /// Asks for all the lights to be off: only firmware that has them says it did. Its number is not
    /// looked at, as others can use the same.
    fn probe_leds(
        &self,
        out: &mut MidiOutputConnection,
        connection: u64,
        dark: bool,
    ) -> Result<(), Over> {
        let mut found = false;
        for _ in 0..if dark { 1 } else { LED_PROBES } {
            match self.ask(out, connection, led::CMD, &led::OFF, REPLY_WAIT)? {
                Some(done) => {
                    found = done;
                    break;
                }
                None => self.let_late_answers_pass(connection),
            }
            // Asked again when there is time.
            if self.lock().dark != dark {
                return Ok(());
            }
        }
        // One that says nothing in the dark may still have them.
        if dark && !found {
            return Ok(());
        }
        {
            let mut state = self.lock();
            if state.connection != connection {
                return Err(Over);
            }
            state.leds = Some(found);
            // Only firmware that has the lights can tell where the knob is.
            if !found && state.master.is_none() {
                state.master = Some(false);
            }
        }
        crate::diag_log(&format!("fm1_leds={found}"));
        if !found {
            self.note_master();
        }
        if let Err(e) = self.store_with(|store| store.leds = found) {
            eprintln!("Patty: {e}");
        }
        self.emit("main", "led-status", ());
        Ok(())
    }

    /// Asks where the MASTER knob is. The answer is what the knob sends when it is turned
    /// (`on_master`); firmware that does not know the question refuses it or says nothing.
    fn ask_master(&self, out: &mut MidiOutputConnection, connection: u64) -> Result<(), Over> {
        for _ in 0..LED_PROBES {
            {
                let mut state = self.lock();
                if state.connection != connection || hold(&mut state).is_some() {
                    return Err(Over);
                }
                if state.master.is_some() {
                    return Ok(());
                }
                state.reply = None;
            }
            if let Err(e) = out.send(&message(CMD_MASTER, &[])) {
                eprintln!("Patty: could not ask for the knob: {e}");
            }
            let end = Instant::now() + REPLY_WAIT;
            let mut state = self.lock();
            while state.connection == connection
                && state.master.is_none()
                && state.reply.is_none()
                && !state.dark
            {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                state = self.wait(state, left);
            }
            if state.connection != connection {
                return Err(Over);
            }
            // Asked again when there is light.
            if state.dark || state.master.is_some() {
                return Ok(());
            }
            if state.reply.is_some() {
                break;
            }
        }
        {
            let mut state = self.lock();
            if state.connection != connection {
                return Err(Over);
            }
            if state.master.is_none() {
                state.master = Some(false);
            }
        }
        self.let_late_answers_pass(connection);
        self.note_master();
        if self.lock().master == Some(false) {
            self.forget_knob();
        }
        Ok(())
    }

    /// Nothing tells where the knob is any more.
    fn forget_knob(&self) {
        if let Some(shared) = self.app.try_state::<Arc<Shared>>() {
            shared.forget_master();
        }
    }

    /// Remembers whether the last device had a knob that tells where it is, for the figure.
    fn note_master(&self) {
        let Some(has) = self.lock().master else {
            return;
        };
        crate::diag_log(&format!("fm1_master={has}"));
        if let Err(e) = self.store_with(|store| store.master = has) {
            eprintln!("Patty: {e}");
        }
        self.emit("main", "lcd-status", ());
    }

    fn has_master(&self) -> bool {
        let master = self.lock().master;
        master.unwrap_or_else(|| self.store().master)
    }

    /// Waits until no more answers come, but not for long.
    fn let_late_answers_pass(&self, connection: u64) {
        let end = Instant::now() + REPLY_WAIT;
        let mut quiet = Instant::now() + QUIET;
        let mut state = self.lock();
        state.reply = None;
        while state.connection == connection {
            if state.reply.take().is_some() {
                quiet = Instant::now() + QUIET;
            }
            let left = quiet.min(end).saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            state = self.wait(state, left);
        }
    }

    /// The answer, or None when there was none in time.
    fn ask(
        &self,
        out: &mut MidiOutputConnection,
        connection: u64,
        cmd: u8,
        payload: &[u8],
        time: Duration,
    ) -> Result<Option<bool>, Over> {
        {
            let mut state = self.lock();
            if state.connection != connection || hold(&mut state).is_some() {
                return Err(Over);
            }
            state.reply = None;
        }
        if let Err(e) = out.send(&message(cmd, payload)) {
            eprintln!("Patty: could not send to the screen: {e}");
        }
        let end = Instant::now() + time;
        let mut state = self.lock();
        loop {
            if state.connection != connection {
                return Err(Over);
            }
            if let Some(done) = state.reply.take() {
                return Ok(Some(done));
            }
            if hold(&mut state).is_some() {
                return Err(Over);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            state = self.wait(state, left);
        }
    }

    fn tell(&self, connection: u64, supported: bool) {
        let changed = {
            let mut state = self.lock();
            if state.connection != connection {
                return;
            }
            if !supported && state.master.is_none() {
                state.master = Some(false);
            } else if supported && state.supported == Some(false) && state.master == Some(false) {
                // It takes pictures after all: the knob is asked for as well.
                state.master = None;
            }
            state.supported.replace(supported) != Some(supported)
        };
        self.changed.notify_all();
        if !changed {
            return;
        }
        crate::diag_log(&format!("lcd_supported={supported}"));
        if supported {
            // It is kept for now even when it cannot be saved.
            if let Err(e) = self.store_with(|store| store.seen = true) {
                eprintln!("Patty: {e}");
            }
        } else {
            self.note_master();
        }
        self.emit_status();
    }

    fn emit_status(&self) {
        nudge();
        crate::float::screen_changed();
        self.emit("main", "lcd-status", self.shown());
    }

    fn emit(&self, window: &str, event: &str, payload: impl Serialize + Clone) {
        if self.app.get_webview_window(window).is_none() {
            return;
        }
        if let Err(e) = self.app.emit_to(window, event, payload) {
            eprintln!("Patty: could not send {event}: {e}");
        }
    }

    /// The window for the screen is offered while a device that has it is connected, and afterwards
    /// as long as no other FM-1 is.
    fn shown(&self) -> bool {
        let supported = self.lock().supported;
        supported.unwrap_or_else(|| self.store().seen)
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn store_with(&self, change: impl FnOnce(&mut Store)) -> Result<(), String> {
        self.store().change(&self.path, change)
    }

    /// Render on changes and at the next minute boundary.
    fn tick(&self) {
        let mut device = device::Device::default();
        let mut seen = 0;
        loop {
            let minute = Instant::now() + until_next_minute();
            let dark = self.lock().dark;
            let active = !dark && self.shown();
            let delay = device.update(self, active);
            if active && self.app.get_webview_window(crate::LCD_WINDOW).is_some() {
                self.emit(crate::LCD_WINDOW, "lcd-tick", ());
            }
            let (count, bell) = &NUDGE;
            let count = count.lock().unwrap_or_else(|p| p.into_inner());
            let (count, _) = bell
                .wait_timeout_while(
                    count,
                    minute.saturating_duration_since(Instant::now()).min(delay),
                    |c| *c == seen,
                )
                .unwrap_or_else(|p| p.into_inner());
            let nudged = *count != seen;
            seen = *count;
            drop(count);
            if nudged {
                thread::sleep(FRONT_SETTLE);
            }
        }
    }

    /// Whether the app in front matters: only for its name, with which the knob is shown (I-02).
    fn follows_front(&self) -> bool {
        shows_profile(&self.store().settings)
    }

    /// The profile of the app in front, when the screen needs it. For Patty itself the one that is open on the page.
    fn front_profile(&self) -> Option<String> {
        if !self.follows_front() {
            return None;
        }
        let front = crate::menus::app_in_use()?;
        let shared = self.app.try_state::<Arc<Shared>>()?;
        if front.eq_ignore_ascii_case(&self.app.package_info().name) {
            return shared.open_profile();
        }
        Some(shared.profile_for_app(&front))
    }
    /// The app in front is heard only while the screen needs it.
    fn hear_front(&self) {
        let on = self.follows_front();
        crate::float::hear_front_for_lcd(&self.app, on);
    }
}

/// What the screen shows. Never saved: the name of the app above and the clock in the middle (the
/// same as `FIRST` in src/js/lcd-state.js), not a black screen.
fn or_first(saved: &Value) -> Value {
    if saved.is_object() {
        return saved.clone();
    }
    filled(&json!({"top": "profile", "main": "clock", "english": crate::i18n::current() != "ja"}))
}

/// With everything that is missing, as `DEFAULTS` in src/js/lcd-state.js: another version may have
/// left something out, and a file to export has to have it all.
pub fn filled(saved: &Value) -> Value {
    let Some(set) = saved.as_object() else {
        return saved.clone();
    };
    let mut all = json!({
        "face": 0, "top": null, "main": null, "foot": null,
        "start": 0, "half": false, "english": false, "week": false, "full": false,
        "light": 0, "lit": 0, "images": ["lcd-patty.png"], "image": 0,
    });
    for (key, value) in set {
        all[key.as_str()] = value.clone();
    }
    all
}

/// Whether the window would save `next` with nothing changed since `saved`: it names every setting,
/// also those a file from before they were there does not have.
fn is_same(saved: &Value, next: &Value) -> bool {
    let all = |settings: &Value| {
        let mut all = filled(settings);
        for key in ["topHidden", "footHidden"] {
            if all.get(key).is_none() {
                all[key] = json!(false);
            }
        }
        all
    };
    next.is_object() && all(&or_first(saved)) == all(next)
}

fn shows_profile(saved: &Value) -> bool {
    or_first(saved).get("top").and_then(Value::as_str) == Some("profile")
}

/// Wakes `tick` before the minute turns.
static NUDGE: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

fn nudge() {
    let (count, bell) = &NUDGE;
    *count.lock().unwrap_or_else(|p| p.into_inner()) += 1;
    bell.notify_all();
}

/// The app in front changed (float.rs hears it).
pub fn front_changed() {
    nudge();
}

/// The window for the screen opened or closed: what it shows can need the song.
pub fn window_changed() {
    nudge();
}

/// The profiles were changed.
pub fn profiles_changed() {
    if let Some(lcd) = LCD.get() {
        lcd.hear_front();
    }
    nudge();
}

/// How long until the next minute starts, by the clock of the computer.
fn until_next_minute() -> Duration {
    let into = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() % 60_000) as u64;
    Duration::from_millis(60_000 - into) + AFTER_MINUTE
}

/// The connection is over, or something else has the device.
struct Over;

/// How long to leave the device alone for something else.
fn hold(state: &mut State) -> Option<Duration> {
    let left = state.hands_off?.saturating_duration_since(Instant::now());
    if left.is_zero() {
        state.hands_off = None;
        return None;
    }
    Some(left)
}

fn open(port: &PortInfo) -> Result<MidiOutputConnection, String> {
    let output = MidiOutput::new("Patty").map_err(|e| e.to_string())?;
    let found = output
        .ports()
        .into_iter()
        .find(|p| output.port_name(p).is_ok_and(|name| name == port.name))
        .ok_or("no such output")?;
    output
        .connect(&found, "Patty out")
        .map_err(|e| e.to_string())
}

// ---------- called from the rest of the app ----------

/// What is kept in `lcd.json`. The pages decide what is in the settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    settings: Value,
    /// A device that takes pictures was connected once.
    #[serde(default)]
    seen: bool,
    /// When the lights of the buttons are on.
    #[serde(default, deserialize_with = "led::Mode::read")]
    led: led::Mode,
    /// The last one had lights in its buttons that can be set.
    #[serde(default)]
    leds: bool,
    /// The last one told where its MASTER knob is.
    #[serde(default)]
    master: bool,
    /// The name and the icon of the profile in use, for the window.
    #[serde(skip)]
    profile: Value,
    /// The last save failed, so the next one is done even when nothing changed.
    #[serde(skip)]
    unsaved: bool,
    /// The file still holds what could not be read.
    #[serde(skip)]
    unread: bool,
    /// The file is being replaced from outside: changes stay in memory.
    #[serde(skip)]
    held: bool,
}

impl Store {
    fn change(&mut self, path: &Path, change: impl FnOnce(&mut Store)) -> Result<(), String> {
        let before = self.clone();
        change(self);
        if *self == before && !self.unsaved {
            return Ok(());
        }
        if self.held {
            self.unsaved = true;
            return Ok(());
        }
        let saved = self.save(path);
        self.unsaved = saved.is_err();
        saved.map_err(|e| tf!("ディスプレイ設定を保存できませんでした: {e}"; e = e))
    }

    fn load(path: &Path) -> Self {
        let (store, unread) = crate::memo::read_or_default::<Store>(path);
        Store { unread, ..store }
    }

    /// Writes what an earlier save could not.
    fn flush(&mut self, path: &Path) -> Result<(), String> {
        if !self.unsaved {
            return Ok(());
        }
        self.change(path, |_| {})
    }

    /// The same, and nothing after it. Nothing is held when that failed.
    fn hold(&mut self, path: &Path) -> Result<(), String> {
        self.flush(path)?;
        self.held = true;
        Ok(())
    }

    fn let_go(&mut self, path: &Path) -> Result<(), String> {
        self.held = false;
        self.change(path, |_| {})
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        crate::memo::keep_unread(path, &mut self.unread)?;
        let json = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        crate::write_atomic(path, &json)
    }
}

pub fn init(app: &AppHandle, dir: &Path) {
    let path = dir.join("lcd.json");
    let store = Store::load(&path);
    let lcd = Lcd {
        app: app.clone(),
        state: Mutex::new(State {
            led_mode: store.led,
            ..Default::default()
        }),
        changed: Condvar::new(),
        store: Mutex::new(store),
        path,
        board: Mutex::default(),
    };
    if LCD.set(lcd).is_err() {
        return;
    }
    if let Some(lcd) = LCD.get() {
        lcd.hear_front();
    }
    for (name, run) in [
        ("patty-lcd", Lcd::work as fn(&Lcd)),
        ("patty-lcd-tick", Lcd::tick),
    ] {
        let started = thread::Builder::new().name(name.into()).spawn(move || {
            if let Some(lcd) = LCD.get() {
                run(lcd);
            }
        });
        if let Err(e) = started {
            eprintln!("Patty: could not start {name}: {e}");
        }
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    sleep::watch();
}

/// An FM-1 was connected, or connected again.
pub fn port_opened(port: &PortInfo) {
    if let Some(lcd) = LCD.get() {
        lcd.update(|state| {
            // A second one keeps its own picture.
            if state.port.is_none() {
                state.port = Some(port.clone());
                state.connection += 1;
                state.settled = false;
                state.asked_firmware = false;
                state.firmware = None;
                state.held = led::Held::default();
                state.leds = None;
                state.master = None;
            }
        });
    }
}

pub fn port_closed(id: &str) {
    let Some(lcd) = LCD.get() else { return };
    let mut closed = false;
    lcd.update(|state| {
        if state.port.as_ref().is_some_and(|port| port.id == id) {
            state.port = None;
            state.connection += 1;
            state.supported = None;
            state.asked_firmware = false;
            state.firmware = None;
            state.hands_off = None;
            state.held = led::Held::default();
            state.leds = None;
            state.master = None;
            closed = true;
        }
    });
    if closed {
        lcd.forget_knob();
        lcd.emit_status();
    }
}

/// A SysEx message from the port given to `port_opened`.
pub fn on_sysex(id: &str, bytes: &[u8]) {
    let Some(lcd) = LCD.get() else { return };
    let mut named = false;
    lcd.update(|state| {
        if state.port.as_ref().is_none_or(|port| port.id != id) {
            return;
        }
        if let Some(done) = answer(bytes) {
            state.reply = Some(done);
            return;
        }
        match firmware_name(bytes) {
            Some(name) if state.asked_firmware => {
                state.asked_firmware = false;
                state.firmware = Some(name);
                named = true;
            }
            Some(_) if state.second_answer.is_some_and(|t| Instant::now() < t) => {}
            _ => state.hands_off = Some(Instant::now() + HANDS_OFF),
        }
    });
    if named {
        lcd.emit_status(); // nobody waits any more for an answer that comes late
    }
}

/// The MASTER knob told where it is. False for another FM-1.
pub fn on_master(id: &str) -> bool {
    let Some(lcd) = LCD.get() else { return false };
    let first = {
        let mut state = lcd.lock();
        if state.port.as_ref().is_none_or(|port| port.id != id) {
            return false;
        }
        state.master.replace(true) != Some(true)
    };
    lcd.changed.notify_all();
    if first {
        // Not here: this is the thread the signals come in on, and it is saved to a file.
        thread::spawn(|| {
            if let Some(lcd) = LCD.get() {
                lcd.note_master();
            }
        });
    }
    true
}

/// A key of an FM-1 went down or up. Called for every one, so it only wakes the thread that sends
/// when a light changes.
pub fn on_key(id: &str, note: u8, down: bool) {
    let Some(lcd) = LCD.get() else { return };
    let mut state = lcd.lock();
    if state.port.as_ref().is_none_or(|port| port.id != id) {
        return;
    }
    let changed = !state.dark && state.held.set(note, down);
    if changed && state.leds == Some(true) && state.led_mode != led::Mode::Off {
        drop(state);
        lcd.changed.notify_all();
    }
}

/// Makes the device dark and waits until it is, but not for long.
pub fn go_dark() {
    let Some(lcd) = LCD.get() else { return };
    let mut state = lcd.lock();
    state.dark = true;
    state.settled = false;
    lcd.changed.notify_all();
    let began = Instant::now();
    let end = began + DARK_WAIT;
    while state.supported == Some(true) && state.hands_off.is_none() && !state.settled {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            crate::diag_log("lcd_dark_timeout");
            return;
        }
        state = lcd.wait(state, left);
    }
    if state.settled {
        crate::diag_log(&format!("lcd_dark ms={}", began.elapsed().as_millis()));
    }
}

/// Makes the device dark without waiting, while the computer is still up. Just before it sleeps the
/// device stops answering after a few rows, which left a black band across the picture.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn turn_dark() {
    if let Some(lcd) = LCD.get() {
        lcd.update(|state| {
            state.dark = true;
            state.settled = false;
        });
    }
}

/// Shows again what it showed before `go_dark`.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn light_up() {
    if let Some(lcd) = LCD.get() {
        let asks_again = {
            let state = lcd.lock();
            state.dark && state.master == Some(true)
        };
        if asks_again {
            // Where it is now sets nothing, as when it was just plugged in.
            lcd.forget_knob();
        }
        lcd.update(|state| {
            // A key let go of in the dark was not heard. Told twice when the displays come on too.
            if state.dark {
                state.held = led::Held::default();
                // Nor was a turn of the knob.
                if state.master == Some(true) {
                    state.master = None;
                }
            }
            state.dark = false;
            state.settled = false;
        });
    }
    // The minute may have turned while it slept.
    nudge();
}

#[derive(Serialize)]
pub struct View {
    settings: Value,
    profile: Value,
    /// Whether the window for the screen is offered.
    shown: bool,
}

pub fn view() -> Option<View> {
    let lcd = LCD.get()?;
    let shown = lcd.shown();
    let store = lcd.store();
    Some(View {
        // Anything else is not read here either, so the page starts with the first settings.
        settings: if store.settings.is_object() {
            store.settings.clone()
        } else {
            Value::Null
        },
        profile: store.profile.clone(),
        shown,
    })
}

/// Whether there is an FM-1 whose screen can be set, or was the last time.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub fn offered() -> bool {
    LCD.get().is_some_and(Lcd::shown)
}

/// What the screen shows, for the cheat sheet.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub fn picture() -> Option<Arc<draw::Canvas>> {
    let lcd = LCD.get().filter(|lcd| lcd.shown())?;
    let board = lcd.board.lock().unwrap_or_else(|p| p.into_inner());
    board.as_ref().map(|(canvas, _)| canvas.clone())
}

pub(crate) fn check_size(value: &Value) -> Result<(), String> {
    if value.to_string().len() > STORE_MAX {
        return Err(t("ディスプレイ設定が大きすぎます").into());
    }
    Ok(())
}

/// For the settings: what the connected FM-1 answered.
pub fn connected_firmware() -> Option<String> {
    LCD.get()?.lock().firmware.clone()
}

/// For the settings: None when the FM-1 has no lights that can be set.
pub fn led_mode() -> Option<led::Mode> {
    let store = LCD.get()?.store();
    store.leds.then_some(store.led)
}

pub fn set_led_mode(mode: led::Mode) -> Result<(), String> {
    let lcd = LCD.get().ok_or(t("FM-1の準備ができていません"))?;
    lcd.update(|state| state.led_mode = mode);
    lcd.store_with(|store| store.led = mode)
}

/// Before `lcd.json` is read: writes what an earlier save could not.
pub fn flush() -> Result<(), String> {
    LCD.get().map_or(Ok(()), |lcd| lcd.store().flush(&lcd.path))
}

/// Before it is replaced from outside: the same, and what is in memory is not written over it any more.
pub fn hold_saves() -> Result<(), String> {
    LCD.get().map_or(Ok(()), |lcd| lcd.store().hold(&lcd.path))
}

/// It was not replaced after all: saves what changed meanwhile.
pub fn resume_saves() {
    if let Some(lcd) = LCD.get()
        && let Err(e) = lcd.store().let_go(&lcd.path)
    {
        eprintln!("Patty: {e}");
    }
}

/// Saves the settings and wakes the renderer.
pub fn set_settings(settings: Value) -> Result<(), String> {
    let lcd = LCD.get().ok_or(t("ディスプレイの準備ができていません"))?;
    check_size(&settings)?;
    let mut others = false;
    let saved = lcd.store_with(|store| {
        // The window saves when it closes too, with nothing changed: the knob still counts then.
        if !is_same(&store.settings, &settings) {
            crate::master::drop_steps();
        }
        others = strips(&store.settings) != strips(&settings);
        store.settings = settings;
    });
    lcd.hear_front();
    nudge();
    if others {
        // The page shows what the MASTER knob does with them.
        lcd.emit("main", "lcd-status", ());
    }
    saved
}

/// Whether there is something in the upper and in the lower strip, hidden or not. The time is not
/// in a strip while the clock is in the middle.
fn strips(saved: &Value) -> (bool, bool) {
    let mut set = or_first(saved);
    set["topHidden"] = json!(false);
    set["footHidden"] = json!(false);
    let shown = draw::Settings::from_json(&set);
    (shown.top.is_some(), shown.foot.is_some())
}

/// What the MASTER knob sets on the screen, in four steps from the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stepped {
    /// Off, 25, 50, 100%.
    Light,
    /// One of `MIDDLE`.
    Main,
    /// No strip, the upper one (on both steps in the middle), both.
    Strips,
}

/// What the MASTER knob puts in the middle, from the left. The same order as in src/js/master.js.
const MIDDLE: [&str; 4] = ["clock", "calendar", "picture", "jacket"];

/// The settings with `what` at `step`; the same names as in src/js/lcd-state.js.
fn at_step(saved: &Value, what: Stepped, step: u8) -> Value {
    let mut set = filled(&or_first(saved));
    match what {
        Stepped::Light if step == 0 => {
            if let Some(light) = set["light"].as_u64().filter(|v| *v <= 2) {
                set["lit"] = json!(light);
            }
            set["light"] = json!("off");
        }
        Stepped::Light => {
            let light = 3 - step.min(3);
            set["light"] = json!(light);
            set["lit"] = json!(light);
        }
        // The time in a strip gives way to the clock when it is drawn. It is not taken away here,
        // so it is there again with the next step.
        Stepped::Main => set["main"] = json!(MIDDLE[usize::from(step.min(3))]),
        Stepped::Strips => {
            // With one strip in use there is only that: hidden on the left half, there on the right.
            let (top, foot) = if strips(&set) == (true, true) {
                (step == 0, step < 3)
            } else {
                (step < 2, step < 2)
            };
            set["topHidden"] = json!(top);
            set["footHidden"] = json!(foot);
        }
    }
    set
}

/// Sets it for the MASTER knob, and tells the window for the screen when it is open.
pub fn set_by_step(what: Stepped, step: u8) -> Result<(), String> {
    let lcd = LCD.get().ok_or(t("ディスプレイの準備ができていません"))?;
    let mut now = Value::Null;
    let mut others = false;
    let saved = lcd.store_with(|store| {
        let next = at_step(&store.settings, what, step);
        others = strips(&store.settings) != strips(&next);
        store.settings = next;
        now = store.settings.clone();
    });
    lcd.hear_front();
    nudge();
    if others {
        lcd.emit("main", "lcd-status", ()); // no new picture tells it while the screen is off
    }
    lcd.emit(crate::LCD_WINDOW, "lcd-switched", &now);
    saved
}

/// `saved` with the strips the MASTER knob left out there again, or `None` when it left out none.
fn with_strips(saved: &Value) -> Option<Value> {
    let hidden = ["topHidden", "footHidden"].map(|key| saved.get(key) == Some(&json!(true)));
    if hidden == [false, false] {
        return None;
    }
    let mut set = saved.clone();
    set["topHidden"] = json!(false);
    set["footHidden"] = json!(false);
    Some(set)
}

/// Shows the strips as they were chosen. For when the MASTER knob does not set them any more:
/// nothing else would bring back what it left out.
pub fn show_strips() -> Result<(), String> {
    let lcd = LCD.get().ok_or(t("ディスプレイの準備ができていません"))?;
    let Some(now) = with_strips(&lcd.store().settings) else {
        return Ok(());
    };
    let saved = lcd.store_with(|store| store.settings = now.clone());
    nudge();
    lcd.emit(crate::LCD_WINDOW, "lcd-switched", &now);
    saved
}

#[cfg(target_os = "macos")]
mod sleep {
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification,
        NSWorkspaceScreensDidWakeNotification, NSWorkspaceWillSleepNotification,
    };
    use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol};

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this type has no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "PattySleepWatcher"]
        struct Watcher;

        unsafe impl NSObjectProtocol for Watcher {}

        impl Watcher {
            #[unsafe(method(screensDidSleep:))]
            fn screens_did_sleep(&self, _note: &NSNotification) {
                crate::diag_log("lcd_screens_off");
                super::turn_dark();
            }

            // The computer waits for this to return before it sleeps.
            #[unsafe(method(willSleep:))]
            fn will_sleep(&self, _note: &NSNotification) {
                crate::diag_log("lcd_will_sleep");
                super::go_dark();
                crate::diag_log("lcd_ready_to_sleep");
            }

            #[unsafe(method(didWake:))]
            fn did_wake(&self, _note: &NSNotification) {
                super::light_up();
            }
        }
    );

    pub fn watch() {
        let Some(mtm) = MainThreadMarker::new() else {
            eprintln!("Patty: sleep can only be watched from the main thread");
            return;
        };
        let watcher: Retained<Watcher> = unsafe { msg_send![Watcher::alloc(mtm), init] };
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        unsafe {
            for (selector, name) in [
                (
                    sel!(screensDidSleep:),
                    NSWorkspaceScreensDidSleepNotification,
                ),
                (sel!(willSleep:), NSWorkspaceWillSleepNotification),
                (sel!(didWake:), NSWorkspaceDidWakeNotification),
                (sel!(didWake:), NSWorkspaceScreensDidWakeNotification),
            ] {
                center.addObserver_selector_name_object(&watcher, selector, Some(name), None);
            }
        }
        // The notification center does not keep it.
        std::mem::forget(watcher);
    }
}

#[cfg(target_os = "windows")]
mod sleep {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
    use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW,
        GetMessageW, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
        PBT_POWERSETTINGCHANGE, RegisterClassExW, TranslateMessage, WM_POWERBROADCAST, WNDCLASSEXW,
    };
    use windows::core::PCWSTR;

    const CLASS_NAME: &str = "PattyLcdSleepWatcher";
    /// The state is also told once when the watching starts: only a change counts.
    static DISPLAYS_OFF: AtomicBool = AtomicBool::new(false);

    /// Whether the displays are off, when that is what the message tells.
    unsafe fn displays_off(lparam: LPARAM) -> Option<bool> {
        let setting = unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref() }?;
        if setting.PowerSetting != GUID_CONSOLE_DISPLAY_STATE || setting.DataLength < 4 {
            return None;
        }
        // 0: off, 1: on, 2: dimmed.
        Some(unsafe { setting.Data.as_ptr().cast::<u32>().read_unaligned() } == 0)
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_POWERBROADCAST {
            match wparam.0 as u32 {
                PBT_APMSUSPEND => {
                    crate::diag_log("lcd_will_sleep");
                    super::go_dark();
                    crate::diag_log("lcd_ready_to_sleep");
                    return LRESULT(1);
                }
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                    super::light_up();
                    return LRESULT(1);
                }
                PBT_POWERSETTINGCHANGE => {
                    if let Some(off) = unsafe { displays_off(lparam) }
                        && DISPLAYS_OFF.swap(off, Ordering::Relaxed) != off
                    {
                        if off {
                            crate::diag_log("lcd_screens_off");
                            super::turn_dark();
                        } else {
                            crate::diag_log("lcd_screens_on");
                            super::light_up();
                        }
                    }
                    return LRESULT(1);
                }
                _ => {}
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub fn watch() {
        let _ = thread::Builder::new()
            .name("patty-lcd-sleep".into())
            .spawn(|| {
                let class: Vec<u16> = CLASS_NAME.encode_utf16().chain(Some(0)).collect();
                let hmod = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
                let hinst = HINSTANCE(hmod.0);
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: hinst,
                    lpszClassName: PCWSTR(class.as_ptr()),
                    ..Default::default()
                };
                unsafe {
                    RegisterClassExW(&wc);
                    // Top-level hidden window (not HWND_MESSAGE) so it receives WM_POWERBROADCAST.
                    let Ok(hwnd) = CreateWindowExW(
                        Default::default(),
                        PCWSTR(class.as_ptr()),
                        PCWSTR::null(),
                        Default::default(),
                        0,
                        0,
                        0,
                        0,
                        None,
                        None,
                        Some(hinst),
                        None,
                    ) else {
                        return;
                    };
                    // Without it the device just stays lit while only the displays are off.
                    if let Err(e) = RegisterPowerSettingNotification(
                        HANDLE(hwnd.0),
                        &GUID_CONSOLE_DISPLAY_STATE,
                        DEVICE_NOTIFY_WINDOW_HANDLE,
                    ) {
                        eprintln!("Patty: could not watch the displays going off: {e}");
                    }
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_window_changes_nothing() {
        let old = json!({"top": "profile", "main": "clock", "light": 1});
        let mut saved = filled(&old);
        (saved["topHidden"], saved["footHidden"]) = (json!(false), json!(false));
        assert!(is_same(&old, &saved));
        assert!(!is_same(&json!([]), &json!([])));
        saved["topHidden"] = json!(true);
        assert!(!is_same(&old, &saved));
    }

    #[test]
    fn a_file_of_a_strange_shape_shows_what_a_new_one_does() {
        for odd in [json!([]), json!("x"), json!(3), json!(true)] {
            assert_eq!(strips(&odd), strips(&Value::Null));
            assert_eq!(
                at_step(&odd, Stepped::Light, 1),
                at_step(&Value::Null, Stepped::Light, 1)
            );
        }
    }

    #[test]
    fn the_first_turn_leaves_nothing_out() {
        for what in [Stepped::Light, Stepped::Main, Stepped::Strips] {
            let set = at_step(&Value::Null, what, 1);
            assert_eq!(filled(&set), set);
        }
        // What an earlier version left out does not change what is shown.
        assert_eq!(filled(&json!({"main": "clock"}))["top"], Value::Null);
        assert_eq!(filled(&Value::Null), Value::Null);
    }

    #[test]
    fn the_strips_come_back_as_they_were_chosen() {
        let set = json!({"top": "date", "main": "jacket", "foot": "song", "light": 1});
        assert_eq!(with_strips(&set), None);
        assert_eq!(with_strips(&Value::Null), None);
        for step in [0, 1] {
            let back = with_strips(&at_step(&set, Stepped::Strips, step)).unwrap();
            assert_eq!(back, at_step(&set, Stepped::Strips, 3));
            assert_eq!(with_strips(&back), None);
        }
    }

    #[test]
    fn the_knob_sets_the_brightness_and_the_strips() {
        let set =
            json!({"top": "date", "main": "picture", "foot": "song", "light": 1, "full": false});
        let light = |step| at_step(&set, Stepped::Light, step)["light"].clone();
        assert_eq!(
            [0, 1, 2, 3].map(light),
            [json!("off"), json!(2), json!(1), json!(0)]
        );
        let off = at_step(&set, Stepped::Light, 0);
        assert_eq!(off["lit"], json!(1));
        // Off already: the brightness to come back to is not lost.
        assert_eq!(at_step(&off, Stepped::Light, 0), off);

        for (step, top, foot) in [
            (0, true, true),
            (1, false, true),
            (2, false, true),
            (3, false, false),
        ] {
            let after = at_step(&set, Stepped::Strips, step);
            assert_eq!(
                (&after["topHidden"], &after["footHidden"]),
                (&json!(top), &json!(foot))
            );
            // What was chosen is kept for the way back.
            for key in ["top", "foot", "full", "light"] {
                assert_eq!(after[key], set[key]);
            }
        }
        // With one of them alone: there, or not.
        for one in [json!({"top": "date"}), json!({"foot": "song", "top": null})] {
            let hidden = [0, 1, 2, 3].map(|step| {
                let after = at_step(&one, Stepped::Strips, step);
                assert_eq!(after["topHidden"], after["footHidden"]);
                after["topHidden"] == json!(true)
            });
            assert_eq!(hidden, [true, true, false, false]);
        }
        // Hidden or not, they are in use; never set, only the upper one is.
        assert_eq!(strips(&at_step(&set, Stepped::Strips, 0)), (true, true));
        assert_eq!(strips(&json!({"foot": "song"})), (false, true));
        assert_eq!(strips(&Value::Null), (true, false));
        // What the middle shows. The time in a strip comes back after the clock.
        let main = |step| at_step(&set, Stepped::Main, step);
        assert_eq!([0, 1, 2, 3].map(|s| main(s)["main"].clone()), MIDDLE);
        assert_eq!(strips(&main(0)), (false, true));
        let after = at_step(&main(0), Stepped::Main, 3);
        assert_eq!(
            (&after["top"], strips(&after)),
            (&json!("date"), (true, true))
        );
        // A screen that is off stays off.
        assert_eq!(at_step(&off, Stepped::Strips, 3)["light"], json!("off"));
        // Never set.
        let first = at_step(&Value::Null, Stepped::Light, 0);
        assert_eq!(
            (&first["main"], &first["light"]),
            (&json!("clock"), &json!("off"))
        );
    }

    #[test]
    fn imported_picture_is_a_centered_square_on_black() {
        use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

        let source = RgbaImage::from_fn(4, 2, |x, _| match x {
            1 | 2 => Rgba([255, 0, 0, 0]),
            _ => Rgba([0, 255, 0, 255]),
        });
        let mut png = std::io::Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(source)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();

        let url = import_picture(&crate::icons::base64_encode(png.get_ref())).unwrap();
        let encoded = url.strip_prefix("data:image/png;base64,").unwrap();
        let bytes = crate::icons::base64_decode(encoded).unwrap();
        let screen = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(screen.dimensions(), (SIZE as u32, SIZE as u32));
        assert!(screen.pixels().all(|pixel| *pixel == Rgba([0, 0, 0, 255])));
    }

    #[test]
    fn the_next_minute_is_never_far() {
        let wait = until_next_minute();
        assert!(
            wait > AFTER_MINUTE && wait <= Duration::from_secs(60) + AFTER_MINUTE,
            "{wait:?}"
        );
    }

    #[test]
    fn messages_are_the_same_as_those_of_the_tool_that_works() {
        // From fm1_lcd_send.py.
        assert_eq!(
            message(CMD_ROW, &[]),
            hex(include_str!("../testdata/lcd_probe.hex"))
        );
        assert_eq!(
            message(CMD_LIGHT, &[2]),
            hex(include_str!("../testdata/lcd_light.hex"))
        );
        let mut row = vec![7, 0];
        row.extend((0..ROW).map(|i| (i * 37 % 256) as u8));
        let sent = message(CMD_ROW, &row);
        assert_eq!(sent.len(), 561);
        assert_eq!(sent, hex(include_str!("../testdata/lcd_row.hex")));
    }

    #[test]
    fn settings_that_cannot_be_read_are_kept_under_another_name() {
        let dir = std::env::temp_dir().join(format!("patty-lcd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lcd.json");
        for broken in ["{ old", "{ older"] {
            std::fs::write(&path, broken).unwrap();
            let mut store = Store::load(&path);
            assert!(!store.seen);
            // It stays until something is saved, as it may be read the next time.
            assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
            store.save(&path).unwrap();
        }
        for (n, broken) in [(1, "{ old"), (2, "{ older")] {
            let bak = dir.join(format!("lcd.json.broken-{n:02}.bak"));
            assert_eq!(std::fs::read_to_string(bak).unwrap(), broken);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn choosing_the_lights_keeps_the_screen_of_1_0_0() {
        let dir = std::env::temp_dir().join(format!("patty-lcd-100-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lcd.json");
        let old = include_str!("../testdata/settings-1.0.0/lcd.json");
        std::fs::write(&path, old).unwrap();
        let mut store = Store::load(&path);
        assert!(!store.unread && store.seen);
        assert_eq!((store.led, store.leds), (led::Mode::Off, false));
        store.led = led::Mode::Always;
        store.save(&path).unwrap();
        let again = Store::load(&path);
        assert_eq!(again.led, led::Mode::Always);
        let old: Value = serde_json::from_str(old).unwrap();
        assert_eq!(again.settings, old["settings"]);
        assert!(again.seen);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn hex(text: &str) -> Vec<u8> {
        let text = text.trim();
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    fn reply(body: &[u8]) -> Vec<u8> {
        [&[0xF0][..], &pack7(body), &[0xF7]].concat()
    }

    #[test]
    fn answers_are_told_from_other_messages() {
        assert_eq!(answer(&reply(&DONE)), Some(true));
        assert_eq!(answer(&reply(&REFUSED)), Some(false));
        assert_eq!(answer(&reply(&[0, 0x59, 1, 2, 3])), None);
        assert_eq!(answer(&[0xF0, 0xF7]), None);
        assert_eq!(answer(&[0x90, 1, 2]), None);
    }

    #[test]
    fn a_device_that_waits_for_firmware_is_left_alone() {
        assert!(is_screen_port("FM-1"));
        assert!(is_screen_port("2- FM-1"));
        assert!(!is_screen_port("OTA-FM-1"));
        assert!(!is_screen_port("SINCO SMC-PAD Pocket-Master"));
    }

    #[test]
    fn the_firmware_is_read_from_its_answer() {
        // Recorded from a device whose version was FM-1_021.
        let mut recorded = vec![
            0xF0, 0x00, 0x32, 0x45, 0x58, 0x01, 0x00, 0x00, 0x23, 0x4D, 0x5A, 0x44, 0x79, 0x05,
            0x46, 0x4C, 0x18,
        ];
        recorded.extend([0; 21]);
        recorded.extend([0x40, 0x05, 0xF7]);
        assert_eq!(firmware_name(&recorded).as_deref(), Some("FM-1_021"));
        assert_eq!(answer(&recorded), None);
        for other in [
            reply(&DONE),
            reply(&[0, 0x59, 0x11, 27, 0, 0]),
            vec![0xF0, 0xF7],
        ] {
            assert_eq!(firmware_name(&other), None);
        }
        let mut empty = vec![0, 0x59, 0x11, 27, 0, 0];
        empty.extend([0; 28]);
        assert_eq!(firmware_name(&reply(&empty)), None);
    }

    #[test]
    fn only_firmware_that_needs_something_is_told_about() {
        use FirmwareNotice::*;
        assert_eq!(firmware_notice("FM-1_231", true), None);
        assert_eq!(firmware_notice("FM-1_213", true), Some(Old));
        assert_eq!(firmware_notice("FM-1_006", true), Some(Old));
        assert_eq!(firmware_notice("FM-1_051", false), Some(Old));
        for stock in ["FM-1_009", "FM-1_014", "FM-1_015"] {
            assert_eq!(firmware_notice(stock, false), Some(Stock));
            assert_eq!(firmware_notice(stock, true), None);
        }
        assert_eq!(firmware_notice("FM-1_016", false), Some(Unsupported));
        for unknown in ["FM-1_017", "FM-1_024", "X_1"] {
            assert_eq!(firmware_notice(unknown, false), None);
            assert_eq!(firmware_notice(unknown, true), None);
        }
        assert_eq!(
            serde_json::to_string(&Unsupported).unwrap(),
            "\"unsupported\""
        );
    }

    fn picture(light: u8, change: &[usize]) -> Picture {
        let mut pixels = vec![0; FRAME];
        for y in change {
            pixels[y * ROW] = 1;
        }
        Picture {
            pixels: Arc::new(pixels),
            light,
        }
    }

    fn send(screen: &mut Screen, wanted: &Picture) -> Vec<Job> {
        std::iter::from_fn(|| {
            let job = screen.job(wanted, None)?;
            screen.sent(job.clone());
            Some(job)
        })
        .collect()
    }

    #[test]
    fn all_of_it_goes_out_at_first_and_then_only_what_changed() {
        let mut screen = Screen::new();
        let first = send(&mut screen, &picture(0, &[]));
        assert_eq!(first.len(), SIZE + 1);
        assert_eq!(first[0], Job::Light(0));
        assert!(send(&mut screen, &picture(0, &[])).is_empty());
        let rows: Vec<usize> = send(&mut screen, &picture(0, &[3, 200]))
            .iter()
            .map(|job| match job {
                Job::Row(y, _) => *y,
                other => panic!("only rows changed: {other:?}"),
            })
            .collect();
        assert_eq!(rows, [3, 200]);
    }

    #[test]
    fn one_message_turns_it_off_and_the_picture_is_still_there_afterwards() {
        let mut screen = Screen::new();
        send(&mut screen, &picture(0, &[10]));
        assert_eq!(send(&mut screen, &Picture::dark()), [Job::Light(OFF)]);
        assert_eq!(send(&mut screen, &picture(1, &[10])), [Job::Light(1)]);
    }

    #[test]
    fn what_was_not_answered_is_sent_again() {
        let mut screen = Screen::new();
        let (wanted, lit) = (picture(0, &[]), Some([0x0F; 11]));
        send(&mut screen, &wanted);
        screen.sent(Job::Leds([0x0F; 11]));
        assert_eq!(screen.job(&wanted, lit), None);
        // Asked to go dark, and to show the same as before again before it answered.
        screen.forget(&Job::Light(OFF));
        assert_eq!(screen.job(&wanted, lit), Some(Job::Light(0)));
        screen.sent(Job::Light(0));
        screen.forget(&Job::Leds(led::OFF));
        assert_eq!(screen.job(&wanted, lit), Some(Job::Leds([0x0F; 11])));
        screen.sent(Job::Leds([0x0F; 11]));
        screen.forget(&Job::Row(7, vec![0; ROW]));
        assert!(matches!(screen.job(&wanted, lit), Some(Job::Row(7, _))));
    }

    #[test]
    fn the_buttons_go_dark_too_when_it_goes_off() {
        let mut screen = Screen::new();
        screen.sent(Job::Light(OFF));
        screen.sent(Job::Leds([0x0F; 11]));
        let job = screen.job(&Picture::dark(), Some(led::OFF));
        assert_eq!(job, Some(Job::Leds(led::OFF)));
        screen.sent(Job::Leds(led::OFF));
        assert_eq!(screen.job(&Picture::dark(), Some(led::OFF)), None);
    }

    #[test]
    fn one_that_cannot_go_off_gets_dim_before_it_gets_black() {
        let mut screen = Screen::new();
        screen.stays_on = true;
        send(&mut screen, &picture(0, &[10]));
        let dark = send(&mut screen, &Picture::dark());
        assert_eq!(dark[0], Job::Light(DIMMEST));
        assert_eq!(dark.len(), 2);
    }

    #[test]
    fn the_lights_go_before_the_rows_and_only_to_a_device_that_has_them() {
        let (mut screen, wanted) = (Screen::new(), picture(0, &[]));
        screen.sent(Job::Light(0));
        assert!(matches!(screen.job(&wanted, None), Some(Job::Row(0, _))));
        let lit = [0x0F; 11];
        assert_eq!(screen.job(&wanted, Some(lit)), Some(Job::Leds(lit)));
        screen.sent(Job::Leds(lit));
        assert!(matches!(
            screen.job(&wanted, Some(lit)),
            Some(Job::Row(0, _))
        ));
        assert_eq!(
            screen.job(&wanted, Some(led::OFF)),
            Some(Job::Leds(led::OFF))
        );
    }

    #[test]
    fn a_picture_that_keeps_changing_still_gets_to_its_end() {
        let mut screen = Screen::new();
        send(&mut screen, &picture(0, &[]));
        // The first row differs again after every row that was sent.
        let mut reached = false;
        for n in 0..4_u8 {
            let mut pixels = vec![0; FRAME];
            pixels[0] = n + 1;
            pixels[100 * ROW] = 1;
            let wanted = Picture {
                pixels: Arc::new(pixels),
                light: 0,
            };
            let Some(job) = screen.job(&wanted, None) else {
                break;
            };
            reached |= matches!(job, Job::Row(100, _));
            screen.sent(job);
        }
        assert!(reached);
    }

    #[test]
    fn what_was_saved_comes_back() {
        let dir = std::env::temp_dir().join(format!("patty-lcd-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lcd.json");
        assert_eq!(Store::load(&path), Store::default());
        let mut store = Store {
            settings: serde_json::json!({ "main": "clock" }),
            seen: true,
            led: led::Mode::Bright,
            ..Default::default()
        };
        store.save(&path).unwrap();
        assert_eq!(Store::load(&path), store);
        std::fs::write(&path, "{").unwrap();
        assert!(Store::load(&path).unread);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_answer_during_an_import_does_not_bring_the_old_settings_back() {
        let dir = std::env::temp_dir().join(format!("patty-lcd-held-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lcd.json");
        let mut store = Store::default();
        store
            .change(&path, |s| s.settings = json!({"main": "clock"}))
            .unwrap();

        store.held = true;
        let imported = r#"{"settings":{"main":"picture"},"led":"bright"}"#;
        std::fs::write(&path, imported).unwrap();
        store.change(&path, |s| s.leds = true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), imported);

        // The import failed, and put the old file back.
        std::fs::write(&path, r#"{"settings":{"main":"clock"}}"#).unwrap();
        store.let_go(&path).unwrap();
        let saved = Store::load(&path);
        assert!(saved.leds);
        assert_eq!(saved.settings, json!({"main": "clock"}));

        // Nothing changed meanwhile: nothing is written.
        store.held = true;
        std::fs::write(&path, imported).unwrap();
        store.let_go(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), imported);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn what_could_not_be_saved_is_written_before_the_file_is_read_or_replaced() {
        let dir = std::env::temp_dir().join(format!("patty-lcd-flush-{}", std::process::id()));
        let path = dir.join("lcd.json");
        let mut store = Store::default();
        // No folder yet: it cannot be written.
        assert!(store.change(&path, |s| s.leds = true).is_err());
        assert!(store.flush(&path).is_err());
        assert!(store.hold(&path).is_err());
        assert!(!store.held);

        std::fs::create_dir_all(&dir).unwrap();
        store.hold(&path).unwrap();
        assert!(store.held);
        assert!(Store::load(&path).leds);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_screen_never_set_up_follows_the_app_in_front() {
        assert!(shows_profile(&Value::Null));
        assert!(shows_profile(&json!({"top": "profile"})));
        assert!(!shows_profile(&json!({"top": "date"})));
        assert!(!shows_profile(&json!({"main": "clock"})));
    }
}
