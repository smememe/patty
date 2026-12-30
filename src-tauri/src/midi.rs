//! MIDI input: watches the system's input ports, keeps a connection open to every port,
//! and forwards each message to the window as a `midi` event. The port list goes out as
//! a `ports` event whenever it changes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::MainEvents;
use midir::{Ignore, MidiInput, MidiInputConnection};
use serde::Serialize;
use tauri::AppHandle;

const SCAN_INTERVAL: Duration = Duration::from_millis(500);
const OPEN_RETRY_BACKOFF: Duration = Duration::from_secs(5);
const SLEEP_DRIFT_THRESHOLD: Duration = Duration::from_secs(3);
const SLEEP_WALL_THRESHOLD: Duration = Duration::from_secs(4);
const CLIENT_NAME: &str = "Patty";

/// Detects OS sleep/wake: the wall clock jumped ahead of the monotonic one, or the wait between two
/// scans (`waited`) took far longer than `SCAN_INTERVAL`. Opening slow ports is no sleep.
fn is_sleep_wake(
    prev_wall: SystemTime,
    now_wall: SystemTime,
    prev_mono: Instant,
    now_mono: Instant,
    waited: Duration,
) -> bool {
    let wall = now_wall.duration_since(prev_wall).unwrap_or(Duration::ZERO);
    let mono = now_mono.saturating_duration_since(prev_mono);
    wall > mono.saturating_add(SLEEP_DRIFT_THRESHOLD) || waited >= SLEEP_WALL_THRESHOLD
}

#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct PortInfo {
    /// Opaque id from the OS (CoreMIDI unique id on macOS). Two units of the same model
    /// share a name but have different ids.
    pub id: String,
    pub name: String,
    /// The unit the port belongs to: the USB serial number where the OS tells it (macOS, Windows),
    /// so two units of one model can be told apart whatever notes they send. None where it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// When it was plugged in, or Patty was started with it (ms since 1970). The same for as long
    /// as the system lists the port: another number means it was unplugged in between.
    pub since: u64,
}

#[derive(Clone, Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MidiMessage {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    Other {
        bytes: Vec<u8>,
    },
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct MidiEvent {
    port_id: String,
    port_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<String>,
    message: MidiMessage,
}

/// Decodes one channel-voice message. Note-on with velocity 0 counts as note-off.
/// Channels are 1-16.
pub fn decode(bytes: &[u8]) -> MidiMessage {
    match bytes {
        [status, note, velocity, ..] if status & 0xF0 == 0x90 => {
            let channel = (status & 0x0F) + 1;
            if *velocity == 0 {
                MidiMessage::NoteOff {
                    channel,
                    note: *note,
                    velocity: 0,
                }
            } else {
                MidiMessage::NoteOn {
                    channel,
                    note: *note,
                    velocity: *velocity,
                }
            }
        }
        [status, note, velocity, ..] if status & 0xF0 == 0x80 => MidiMessage::NoteOff {
            channel: (status & 0x0F) + 1,
            note: *note,
            velocity: *velocity,
        },
        [status, controller, value, ..] if status & 0xF0 == 0xB0 => MidiMessage::ControlChange {
            channel: (status & 0x0F) + 1,
            controller: *controller,
            value: *value,
        },
        _ => MidiMessage::Other {
            bytes: bytes.to_vec(),
        },
    }
}

#[derive(Default)]
pub struct MidiState {
    ports: Mutex<Vec<PortInfo>>,
}

impl MidiState {
    pub fn ports(&self) -> Vec<PortInfo> {
        self.ports.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

/// Starts the background scanner. It never returns an error to the caller: problems are
/// logged and retried on the next scan.
/// Receives every decoded message with the port it came from.
pub type Handler = Arc<dyn Fn(&PortInfo, &MidiMessage) + Send + Sync>;
/// Called with the names of previously open MIDI ports that disappeared (unplugged / powered off).
pub type DisconnectHandler = Arc<dyn Fn(&[String]) + Send + Sync>;

pub fn start(
    app: AppHandle,
    state: Arc<MidiState>,
    handler: Handler,
    on_disconnect: DisconnectHandler,
) {
    thread::Builder::new()
        .name("patty-midi-scan".into())
        .spawn(move || scan_loop(app, state, handler, on_disconnect))
        .expect("failed to start the MIDI scan thread");
}

fn scan_loop(
    app: AppHandle,
    state: Arc<MidiState>,
    handler: Handler,
    on_disconnect: DisconnectHandler,
) {
    // Keyed by `(id, name)` because Windows WinMM can report the same USB device interface path
    // (`id`) for multiple ports on the same device (e.g. SMC-PAD Pocket's 3 MIDI ports).
    let mut connections: HashMap<(String, String), Connection> = HashMap::new();
    // Ports that failed to open (e.g. exclusively locked by a DAW on Windows): retry with backoff
    // and avoid spamming stderr every 500 ms.
    let mut failed_ports: HashMap<(String, String), Instant> = HashMap::new();
    // Remember each port's `unit_of` result so we do not query CoreMIDI / CfgMgr32 every 500 ms.
    let mut unit_cache: HashMap<String, Unit> = HashMap::new();
    // When each listed port was first seen (`PortInfo::since`). A sleep does not touch it.
    let mut seen: HashMap<(String, String), u64> = HashMap::new();
    // Reuse a single `MidiInput` client for port scanning instead of creating/disposing a
    // CoreMIDI/WinMM client every scan tick.
    let mut scanner: Option<MidiInput> = None;
    let mut prev_wall = SystemTime::now();
    let mut prev_mono = Instant::now();
    let mut waited = Duration::ZERO;
    loop {
        let now_wall = SystemTime::now();
        let now_mono = Instant::now();
        if is_sleep_wake(prev_wall, now_wall, prev_mono, now_mono, waited) {
            // Logged so a false detection (App Nap, heavy load) can be told apart from a real sleep.
            let wall = now_wall.duration_since(prev_wall).unwrap_or(Duration::ZERO);
            let mono = now_mono.saturating_duration_since(prev_mono);
            crate::diag_log(&format!(
                "sleep_wake wall={}ms mono={}ms ports={}",
                wall.as_millis(),
                mono.as_millis(),
                connections.len()
            ));
            if !connections.is_empty() {
                let (ids, gone): (Vec<String>, Vec<String>) =
                    connections.drain().map(|(key, _)| key).unzip();
                on_disconnect(&gone);
                ids.iter().for_each(|id| crate::lcd::port_closed(id));
            }
            failed_ports.clear();
            unit_cache.clear();
            scanner = None;
        }
        prev_wall = now_wall;
        prev_mono = now_mono;

        if scanner.is_none() {
            match MidiInput::new(CLIENT_NAME) {
                Ok(input) => scanner = Some(input),
                Err(e) => {
                    eprintln!("Patty: could not initialize MIDI scanner: {e}");
                    waited = wait_for_next_scan();
                    continue;
                }
            }
        }
        match list_ports_with(
            scanner.as_ref().expect("scanner initialized"),
            &mut unit_cache,
        ) {
            Ok(mut found) => {
                keep_since(&mut seen, &mut found, unix_ms(SystemTime::now()));
                unit_cache.retain(|id, _| found.iter().any(|(p, _)| &p.id == id));
                // Close connections whose port has gone; let go of what is pressed on them.
                let mut gone: Vec<String> = Vec::new();
                let mut gone_ids: Vec<String> = Vec::new();
                connections.retain(|(id, name), conn| {
                    let Some((p, _)) = found.iter().find(|(p, _)| &p.id == id && &p.name == name)
                    else {
                        gone.push(name.clone());
                        // Ports of one device share the id on Windows.
                        if crate::lcd::is_screen_port(name) {
                            gone_ids.push(id.clone());
                        }
                        return false;
                    };
                    // A serial number read only on a later scan: what the port sends from now on
                    // carries it. The port stays open, so nothing held on it is let go.
                    conn.set_unit(&p.unit);
                    true
                });
                failed_ports.retain(|(id, name), _| {
                    found.iter().any(|(p, _)| &p.id == id && &p.name == name)
                });
                if !gone.is_empty() {
                    on_disconnect(&gone);
                }
                gone_ids.iter().for_each(|id| crate::lcd::port_closed(id));
                let now = Instant::now();
                for (info, port) in &found {
                    let key = (info.id.clone(), info.name.clone());
                    if connections.contains_key(&key) {
                        continue;
                    }
                    if let Some(last_fail) = failed_ports.get(&key)
                        && now.saturating_duration_since(*last_fail) < OPEN_RETRY_BACKOFF
                    {
                        continue;
                    }
                    let first_failure = !failed_ports.contains_key(&key);
                    match connect(&app, info.clone(), port, handler.clone()) {
                        Ok(conn) => {
                            failed_ports.remove(&key);
                            connections.insert(key, conn);
                            if crate::lcd::is_screen_port(&info.name) {
                                crate::lcd::port_opened(info);
                            }
                        }
                        Err(e) => {
                            failed_ports.insert(key, now);
                            if first_failure {
                                eprintln!("Patty: could not open MIDI port {:?}: {e}", info.name);
                            }
                        }
                    }
                }
                // Only report ports that were actually opened, so a busy/exclusive port on Windows
                // is not falsely shown as connected in the UI.
                let infos: Vec<PortInfo> = found
                    .into_iter()
                    .filter(|(i, _)| connections.contains_key(&(i.id.clone(), i.name.clone())))
                    .map(|(i, _)| i)
                    .collect();
                let changed = {
                    let mut current = state.ports.lock().unwrap_or_else(|p| p.into_inner());
                    let changed = *current != infos;
                    *current = infos.clone();
                    changed
                };
                if changed && let Err(e) = app.emit_main("ports", &infos) {
                    eprintln!("Patty: could not send the port list to the window: {e}");
                }
            }
            Err(e) => {
                eprintln!("Patty: could not list MIDI ports: {e}");
                scanner = None;
            }
        }
        waited = wait_for_next_scan();
    }
}

/// Waits until the next scan, and says how long that took on the clock on the wall.
fn wait_for_next_scan() -> Duration {
    let began = SystemTime::now();
    pause();
    SystemTime::now()
        .duration_since(began)
        .unwrap_or(Duration::ZERO)
}

/// On macOS the scan thread must run its CFRunLoop: CoreMIDI delivers
/// its "setup changed" notifications there, and without them the process keeps the endpoint list
/// it saw at launch (devices plugged in later never appear, unplugged ones linger).
#[cfg(target_os = "macos")]
fn pause() {
    use core_foundation::runloop::{CFRunLoop, kCFRunLoopDefaultMode};
    let deadline = std::time::Instant::now() + SCAN_INTERVAL;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, left, false);
    }
}

#[cfg(not(target_os = "macos"))]
fn pause() {
    thread::sleep(SCAN_INTERVAL);
}

/// What a port said about its unit (`unit_of`), and since when it has been asked.
struct Unit {
    unit: Option<String>,
    since: Instant,
}

/// How long a port that tells no unit yet is asked again (once a scan): a driver can take a few
/// seconds after the unit is plugged in before it reports the serial number.
const UNIT_WAIT: Duration = Duration::from_secs(10);

/// An open port, with the unit its messages carry (it can be learnt after the port opened).
struct Connection {
    _conn: MidiInputConnection<()>,
    info: Arc<std::sync::RwLock<PortInfo>>,
}

impl Connection {
    fn set_unit(&self, unit: &Option<String>) {
        let mut info = self.info.write().unwrap_or_else(|p| p.into_inner());
        if info.unit != *unit {
            crate::diag_log(&format!(
                "midi_unit_learnt port={:?} had={} now={}",
                info.name,
                info.unit.is_some(),
                unit.is_some()
            ));
            info.unit = unit.clone();
        }
    }
}

fn list_ports_with(
    input: &MidiInput,
    unit_cache: &mut HashMap<String, Unit>,
) -> Result<Vec<(PortInfo, midir::MidiInputPort)>, String> {
    let mut out = Vec::new();
    // Windows WinMM can give several ports of one unit the same id: ask once a scan per id.
    let mut asked: std::collections::HashSet<String> = std::collections::HashSet::new();
    for port in input.ports() {
        // A port that vanished (its name can no longer be read) is skipped quietly: it is not fatal
        // for the whole scan, and CoreMIDI may keep listing it for a while, so no log every second.
        if let Ok(name) = input.port_name(&port) {
            let id = port.id();
            let mut fresh = false;
            let entry = unit_cache.entry(id.clone()).or_insert_with(|| {
                fresh = true;
                Unit {
                    unit: None,
                    since: Instant::now(),
                }
            });
            // Just after a unit is plugged in, its serial number can still be unreadable: ask
            // again (once a scan) for a while before settling on none.
            if entry.unit.is_none()
                && (fresh || entry.since.elapsed() < UNIT_WAIT)
                && asked.insert(id.clone())
            {
                entry.unit = unit_of(&id);
            }
            let unit = entry.unit.clone();
            let info = PortInfo {
                unit,
                id,
                name,
                since: 0, // `keep_since`
            };
            out.push((info, port));
        }
    }
    Ok(out)
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Fills in `PortInfo::since`: `now` for a port that was not listed the last time.
fn keep_since<T>(seen: &mut HashMap<(String, String), u64>, found: &mut [(PortInfo, T)], now: u64) {
    *seen = found
        .iter()
        .map(|(p, _)| {
            let key = (p.id.clone(), p.name.clone());
            let since = seen.get(&key).copied().unwrap_or(now);
            (key, since)
        })
        .collect();
    for (p, _) in found {
        p.since = seen[&(p.id.clone(), p.name.clone())];
    }
}

/// Whether ports say which unit they belong to on this system (`unit_of`).
pub const TELLS_UNITS: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// The longest unit id kept (`config.rs` refuses longer ones).
pub const UNIT_MAX: usize = 64;

/// What a unit is remembered by: its serial number, or the id CoreMIDI gives the device when it
/// has none (the same for a unit wherever it is plugged in).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn unit_key(serial: Option<&str>, device_id: Option<i32>) -> Option<String> {
    let serial = serial.map(str::trim).filter(|s| !s.is_empty());
    let key = match (serial, device_id) {
        (Some(s), _) => s.to_string(),
        (None, Some(id)) if id != 0 => format!("mid:{id}"),
        _ => return None,
    };
    (key.chars().count() <= UNIT_MAX).then_some(key)
}

/// The unit a port (midir's id: the unique id of the CoreMIDI endpoint) belongs to. One unit has
/// several ports (three on the SMC-PAD Pocket): all of them give the same answer.
#[cfg(target_os = "macos")]
fn unit_of(port_id: &str) -> Option<String> {
    use core_foundation::base::TCFType;
    use core_foundation::string::{CFString, CFStringRef};
    use coremidi_sys as cm;

    let unique: i32 = port_id.parse().ok()?;
    // SAFETY: plain CoreMIDI lookups with out-parameters that live on this stack; every status is
    // checked before its result is used, and the one string returned is owned (create rule).
    unsafe {
        let (mut object, mut kind) = (0, 0);
        if cm::MIDIObjectFindByUniqueID(unique, &mut object, &mut kind) != 0
            || kind != cm::kMIDIObjectType_Source
        {
            return None;
        }
        let mut entity = 0;
        if cm::MIDIEndpointGetEntity(object, &mut entity) != 0 || entity == 0 {
            return None;
        }
        let mut device = 0;
        if cm::MIDIEntityGetDevice(entity, &mut device) != 0 || device == 0 {
            return None;
        }
        let name = CFString::from_static_string("SerialNumber");
        let mut found: CFStringRef = std::ptr::null();
        let serial = (cm::MIDIObjectGetStringProperty(
            device,
            name.as_concrete_TypeRef() as _,
            &mut found as *mut CFStringRef as _,
        ) == 0
            && !found.is_null())
        .then(|| CFString::wrap_under_create_rule(found).to_string());
        let mut id = 0;
        let id = (cm::MIDIObjectGetIntegerProperty(device, cm::kMIDIPropertyUniqueID, &mut id)
            == 0)
            .then_some(id);
        unit_key(serial.as_deref(), id)
    }
}

/// Result of inspecting a Windows Device Instance ID while walking up to the USB device node.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum UsbNodeSerial {
    /// Reached the parent USB device node (`USB\VID_...` without `&MI_...`) and found a valid
    /// serial number (no `&`, non-empty, within `UNIT_MAX`).
    Serial(String),
    /// Reached the parent USB device node, but its instance part is location-based (contains `&`)
    /// or otherwise unusable: stop walking and fall back to note-based matching.
    NoSerial,
    /// Not the parent USB device node yet (e.g. a composite interface `USB\VID_...&MI_00\...` or
    /// a child software/audio node): keep walking to the parent.
    KeepWalking,
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn inspect_windows_device_id(device_id: &str) -> UsbNodeSerial {
    let mut parts = device_id.splitn(3, '\\');
    let Some(bus) = parts.next() else {
        return UsbNodeSerial::KeepWalking;
    };
    let Some(hw) = parts.next() else {
        return UsbNodeSerial::KeepWalking;
    };
    let Some(instance) = parts.next() else {
        return UsbNodeSerial::KeepWalking;
    };
    if !bus.eq_ignore_ascii_case("USB") {
        return UsbNodeSerial::KeepWalking;
    }
    let hw_upper = hw.to_ascii_uppercase();
    if !hw_upper.starts_with("VID_") || hw_upper.contains("&MI_") {
        return UsbNodeSerial::KeepWalking;
    }
    let serial = instance.trim();
    if serial.is_empty() || serial.contains('&') || serial.chars().count() > UNIT_MAX {
        return UsbNodeSerial::NoSerial;
    }
    UsbNodeSerial::Serial(serial.to_string())
}

/// Windows: `midir` (WinMM) already returns the `DRV_QUERYDEVICEINTERFACE` path as `port_id`.
/// Walk via CfgMgr32 from that device interface to its parent USB Device Instance ID and take the
/// trailing serial number; any failure or location-based id (`&`) returns `None`.
#[cfg(target_os = "windows")]
fn unit_of(port_id: &str) -> Option<String> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_ID_Size, CM_Get_Device_IDW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
        CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_BUFFER_SMALL, CR_SUCCESS,
    };
    use windows::Win32::Devices::Properties::{
        DEVPKEY_Device_InstanceId, DEVPROP_TYPE_STRING, DEVPROPTYPE,
    };
    use windows::core::PCWSTR;

    if port_id.is_empty() {
        return None;
    }
    let mut wide_iface: Vec<u16> = port_id.encode_utf16().collect();
    wide_iface.push(0);

    // SAFETY: All pointers reference stack/Vec buffers owned by this function, sizes are queried
    // first and checked before reading, and every CONFIGRET is checked for CR_SUCCESS.
    unsafe {
        let mut prop_type = DEVPROPTYPE(0);
        let mut buf_bytes: u32 = 0;
        let cr = CM_Get_Device_Interface_PropertyW(
            PCWSTR(wide_iface.as_ptr()),
            &DEVPKEY_Device_InstanceId,
            &mut prop_type,
            None,
            &mut buf_bytes,
            0,
        );
        if (cr != CR_BUFFER_SMALL && cr != CR_SUCCESS) || !(2..=64 * 1024).contains(&buf_bytes) {
            return None;
        }
        let mut raw = vec![0u8; buf_bytes as usize];
        let mut actual_bytes = buf_bytes;
        let cr = CM_Get_Device_Interface_PropertyW(
            PCWSTR(wide_iface.as_ptr()),
            &DEVPKEY_Device_InstanceId,
            &mut prop_type,
            Some(raw.as_mut_ptr()),
            &mut actual_bytes,
            0,
        );
        if cr != CR_SUCCESS || prop_type != DEVPROP_TYPE_STRING {
            return None;
        }
        let byte_len = (actual_bytes as usize).min(raw.len());
        let mut wide_id: Vec<u16> = raw[..byte_len]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        if let Some(nul) = wide_id.iter().position(|&u| u == 0) {
            wide_id.truncate(nul);
        }
        if wide_id.is_empty() {
            return None;
        }

        let initial_id = String::from_utf16(&wide_id).ok()?;
        match inspect_windows_device_id(&initial_id) {
            UsbNodeSerial::Serial(s) => return Some(s),
            UsbNodeSerial::NoSerial => return None,
            UsbNodeSerial::KeepWalking => {}
        }

        wide_id.push(0);
        let mut devinst: u32 = 0;
        if CM_Locate_DevNodeW(
            &mut devinst,
            PCWSTR(wide_id.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        ) != CR_SUCCESS
        {
            return None;
        }

        for _ in 0..16 {
            let mut parent: u32 = 0;
            if CM_Get_Parent(&mut parent, devinst, 0) != CR_SUCCESS {
                return None;
            }
            devinst = parent;

            let mut chars: u32 = 0;
            if CM_Get_Device_ID_Size(&mut chars, devinst, 0) != CR_SUCCESS
                || !(1..=32 * 1024).contains(&chars)
            {
                return None;
            }
            let mut id_buf = vec![0u16; chars as usize + 1];
            if CM_Get_Device_IDW(devinst, &mut id_buf, 0) != CR_SUCCESS {
                return None;
            }
            if let Some(nul) = id_buf.iter().position(|&u| u == 0) {
                id_buf.truncate(nul);
            }
            let current_id = String::from_utf16(&id_buf).ok()?;
            match inspect_windows_device_id(&current_id) {
                UsbNodeSerial::Serial(s) => return Some(s),
                UsbNodeSerial::NoSerial => return None,
                UsbNodeSerial::KeepWalking => {}
            }
        }
        None
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn unit_of(_port_id: &str) -> Option<String> {
    None
}

fn connect(
    app: &AppHandle,
    info: PortInfo,
    port: &midir::MidiInputPort,
    handler: Handler,
) -> Result<Connection, String> {
    let mut input = MidiInput::new(CLIENT_NAME).map_err(|e| e.to_string())?;
    // Timing and active sensing are not needed. SysEx is how the screen of the FM-1 answers.
    let has_screen = crate::lcd::is_screen_port(&info.name);
    input.ignore(if has_screen {
        Ignore::TimeAndActiveSense
    } else {
        Ignore::All
    });
    let app = app.clone();
    let port_name = info.name.clone();
    let shared = Arc::new(std::sync::RwLock::new(info));
    let cell = Arc::clone(&shared);
    input
        .connect(
            port,
            &format!("{CLIENT_NAME} in"),
            move |_stamp, bytes, _| {
                let info = cell.read().unwrap_or_else(|p| p.into_inner()).clone();
                if bytes.first() == Some(&0xF0) {
                    crate::lcd::on_sysex(&info.id, bytes);
                    return;
                }
                let message = decode(bytes);
                if has_screen {
                    match message {
                        MidiMessage::NoteOn { note, .. } => {
                            crate::lcd::on_key(&info.id, note, true)
                        }
                        MidiMessage::NoteOff { note, .. } => {
                            crate::lcd::on_key(&info.id, note, false)
                        }
                        _ => {}
                    }
                }
                handler(&info, &message);
                let event = MidiEvent {
                    port_id: info.id.clone(),
                    port_name: info.name.clone(),
                    unit: info.unit.clone(),
                    message,
                };
                if let Err(e) = app.emit_main("midi", &event) {
                    eprintln!("Patty: could not forward a MIDI message: {e}");
                }
            },
            (),
        )
        .map(|conn| Connection {
            _conn: conn,
            info: shared,
        })
        .map_err(|e| format!("{e} ({port_name})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_keeps_its_time_until_it_is_unplugged() {
        let port = |id: &str| {
            let info = PortInfo {
                unit: None,
                id: id.into(),
                name: "FM-1".into(),
                since: 0,
            };
            (info, ())
        };
        let mut seen = HashMap::new();
        let mut scan = |ids: &[&str], now| {
            let mut found: Vec<_> = ids.iter().map(|id| port(id)).collect();
            keep_since(&mut seen, &mut found, now);
            found.iter().map(|(p, _)| p.since).collect::<Vec<_>>()
        };
        assert_eq!(scan(&["a"], 1), [1]);
        assert_eq!(scan(&["b", "a"], 2), [2, 1]);
        assert_eq!(scan(&["b"], 3), [2]);
        assert_eq!(scan(&["a", "b"], 4), [4, 2]);
    }

    #[test]
    fn note_on_and_off() {
        assert_eq!(
            decode(&[0x99, 36, 1]),
            MidiMessage::NoteOn {
                channel: 10,
                note: 36,
                velocity: 1
            }
        );
        assert_eq!(
            decode(&[0x80, 41, 100]),
            MidiMessage::NoteOff {
                channel: 1,
                note: 41,
                velocity: 100
            }
        );
    }

    #[test]
    fn note_on_with_zero_velocity_is_note_off() {
        assert_eq!(
            decode(&[0x90, 60, 0]),
            MidiMessage::NoteOff {
                channel: 1,
                note: 60,
                velocity: 0
            }
        );
    }

    #[test]
    fn a_unit_is_known_by_its_serial_number_or_else_the_id_of_the_device() {
        assert_eq!(
            unit_key(Some("433039383036352E"), Some(559774911)).as_deref(),
            Some("433039383036352E")
        );
        assert_eq!(unit_key(Some("  "), Some(-5)).as_deref(), Some("mid:-5"));
        assert_eq!(unit_key(None, Some(7)).as_deref(), Some("mid:7"));
        assert_eq!(unit_key(None, Some(0)), None);
        assert_eq!(unit_key(None, None), None);
        assert_eq!(unit_key(Some(&"x".repeat(UNIT_MAX + 1)), Some(7)), None);
    }

    #[test]
    fn windows_device_id_extracts_usb_serial_and_rejects_location_based() {
        assert_eq!(
            inspect_windows_device_id(r"USB\VID_4353&PID_4B4D\433039383036352E"),
            UsbNodeSerial::Serial("433039383036352E".into())
        );
        assert_eq!(
            inspect_windows_device_id(r"usb\vid_4353&pid_4b4d\4150353835313708"),
            UsbNodeSerial::Serial("4150353835313708".into())
        );
        // Composite interface child: keep walking to parent USB device node.
        assert_eq!(
            inspect_windows_device_id(r"USB\VID_4353&PID_4B4D&MI_00\7&123456&0&0000"),
            UsbNodeSerial::KeepWalking
        );
        // Non-USB node: keep walking.
        assert_eq!(
            inspect_windows_device_id(r"SWD\MMDEVAPI\{0.0.0.00000000}"),
            UsbNodeSerial::KeepWalking
        );
        // Parent USB device node without serial (location-based contains `&`): stop and return None.
        assert_eq!(
            inspect_windows_device_id(r"USB\VID_4353&PID_4B4D\6&C8F8622&0&0001"),
            UsbNodeSerial::NoSerial
        );
        // Overlong serial: rejected.
        assert_eq!(
            inspect_windows_device_id(&format!(
                r"USB\VID_4353&PID_4B4D\{}",
                "x".repeat(UNIT_MAX + 1)
            )),
            UsbNodeSerial::NoSerial
        );
    }

    #[test]
    fn control_change_and_other() {
        assert_eq!(
            decode(&[0xB2, 7, 64]),
            MidiMessage::ControlChange {
                channel: 3,
                controller: 7,
                value: 64
            }
        );
        assert_eq!(decode(&[0xF8]), MidiMessage::Other { bytes: vec![0xF8] });
    }

    #[test]
    fn sleep_wake_detection_catches_wall_jump_and_ignores_normal_ticks() {
        let w0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let m0 = Instant::now();
        // Normal 500 ms scan tick.
        assert!(!is_sleep_wake(
            w0,
            w0 + Duration::from_millis(500),
            m0,
            m0 + Duration::from_millis(500),
            Duration::from_millis(500),
        ));
        // macOS sleep: monotonic paused at 500 ms while wall clock advanced by 10 seconds.
        assert!(is_sleep_wake(
            w0,
            w0 + Duration::from_secs(10),
            m0,
            m0 + Duration::from_millis(500),
            Duration::from_millis(500),
        ));
        // Opening the ports took long, which is no sleep.
        assert!(!is_sleep_wake(
            w0,
            w0 + Duration::from_secs(6),
            m0,
            m0 + Duration::from_secs(6),
            Duration::from_millis(500),
        ));
        // Windows sleep: both clocks jumped by 10 seconds.
        assert!(is_sleep_wake(
            w0,
            w0 + Duration::from_secs(10),
            m0,
            m0 + Duration::from_secs(10),
            Duration::from_millis(10_000),
        ));
    }
}
