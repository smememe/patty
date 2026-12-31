//! Keep the output device on one thread and release it after five quiet seconds.
use crate::i18n::t;
use rodio::{
    Decoder, OutputStreamBuilder, Sink, Source,
    cpal::traits::{DeviceTrait, HostTrait},
};
use std::{
    io::Cursor,
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::Duration,
};

const FILES: &[(&str, &[u8])] = &[
    ("ode", include_bytes!("../../src/sounds/ode.m4a")),
    ("wedding", include_bytes!("../../src/sounds/wedding.m4a")),
    ("fanfare", include_bytes!("../../src/sounds/fanfare.m4a")),
    ("drumroll", include_bytes!("../../src/sounds/drumroll.m4a")),
    (
        "drumrollPlus",
        include_bytes!("../../src/sounds/drumrollPlus.m4a"),
    ),
    ("clap", include_bytes!("../../src/sounds/clap.wav")),
    ("clapPlus", include_bytes!("../../src/sounds/clapPlus.wav")),
    ("crash", include_bytes!("../../src/sounds/crash.wav")),
    ("shaker", include_bytes!("../../src/sounds/shaker.wav")),
    ("thud", include_bytes!("../../src/sounds/thud.wav")),
];
static VOLUME: AtomicU8 = AtomicU8::new(50);
static AUDIO: OnceLock<mpsc::Sender<Request>> = OnceLock::new();
enum Request {
    Play(usize, bool),
    EndPreview,
    Level,
}
pub fn is_known(id: &str) -> bool {
    FILES.iter().any(|s| s.0 == id)
}
fn send(req: Request) -> Result<(), String> {
    AUDIO
        .get()
        .ok_or(t("音の準備ができていません"))?
        .send(req)
        .map_err(|e| e.to_string())
}
fn request(id: &str, preview: bool) -> Result<(), String> {
    send(Request::Play(
        FILES
            .iter()
            .position(|s| s.0 == id)
            .ok_or(t("この音はありません"))?,
        preview,
    ))
}
pub fn play(id: &str) -> Result<(), String> {
    request(id, false)
}
#[tauri::command]
pub fn preview_sound(id: Option<String>) -> Result<(), String> {
    match id {
        Some(id) => request(&id, true),
        None => send(Request::EndPreview),
    }
}
#[tauri::command]
pub fn sound_volume() -> u8 {
    VOLUME.load(Ordering::Relaxed)
}
#[tauri::command]
pub fn set_sound_volume(app: tauri::AppHandle, volume: u8) -> Result<(), String> {
    use tauri::Manager;
    if volume > 100 {
        return Err(t("音量が範囲外です").into());
    }
    crate::write_atomic(
        &app.path()
            .app_config_dir()
            .map_err(|e| e.to_string())?
            .join("volume.json"),
        volume.to_string().as_bytes(),
    )?;
    VOLUME.store(volume, Ordering::Relaxed);
    send(Request::Level)
}
// Apply the ramp on the audio clock, even when the request thread is idle.
struct Fading<S> {
    source: S,
    stopping: Arc<AtomicBool>,
    frames: u32,
    frame: u32,
    channel: u16,
}
impl<S: Source> Fading<S> {
    fn new(source: S, stopping: Arc<AtomicBool>) -> Self {
        let frames = (source.sample_rate() * 60 / 1000).max(1);
        Self {
            source,
            stopping,
            frames,
            frame: 0,
            channel: 0,
        }
    }
}
impl<S: Source> Iterator for Fading<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 && self.stopping.load(Ordering::Relaxed) {
            if self.frame == self.frames {
                return None;
            }
            self.frame += 1;
        }
        self.channel = (self.channel + 1) % self.channels();
        let sample = self.source.next()?;
        Some(if self.frame == 0 {
            sample
        } else {
            sample * (1. - self.frame as f32 / self.frames as f32)
        })
    }
}
impl<S: Source> Source for Fading<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}
struct Voice<T> {
    stopping: Arc<AtomicBool>,
    id: usize,
    preview: bool,
    output: T,
}
// Keep the Sink alive until empty, but exclude fading voices from toggles.
fn stop<T>(voices: &[Voice<T>], matches: impl Fn(&Voice<T>) -> bool) {
    for v in voices.iter().filter(|v| matches(v)) {
        v.stopping.store(true, Ordering::Relaxed);
    }
}
fn trigger<T>(
    voices: &mut Vec<Voice<T>>,
    id: usize,
    preview: bool,
    start: impl FnOnce(Arc<AtomicBool>) -> Result<T, String>,
) -> Result<(), String> {
    let song = |index: usize| matches!(FILES[index].0, "ode" | "wedding");
    let restart = matches!(FILES[id].0, "fanfare" | "drumroll" | "drumrollPlus");
    let toggle = song(id)
        && voices
            .iter()
            .any(|v| v.id == id && !v.stopping.load(Ordering::Relaxed));
    stop(voices, |v| {
        preview || (song(id) && song(v.id)) || (restart && v.id == id)
    });
    if !toggle {
        let stopping = Arc::default();
        voices.push(Voice {
            id,
            preview,
            output: start(Arc::clone(&stopping))?,
            stopping,
        });
    }
    Ok(())
}
pub fn init(dir: &Path) {
    if let Ok(data) = std::fs::read(dir.join("volume.json"))
        && let Ok(v) = serde_json::from_slice::<u8>(&data)
        && v <= 100
    {
        VOLUME.store(v, Ordering::Relaxed);
    }
    let (tx, rx) = mpsc::channel();
    let _ = AUDIO.set(tx);
    std::thread::spawn(move || {
        let mut device = None;
        let mut voices: Vec<Voice<Sink>> = Vec::new();
        loop {
            let req = match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(r) => r,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {
                    voices.retain(|v| !v.output.empty());
                    if voices.is_empty() {
                        device = None;
                    }
                    continue;
                }
            };
            voices.retain(|v| !v.output.empty());
            let gain = (sound_volume() as f32 / 100.).powi(2);
            match req {
                Request::EndPreview => stop(&voices, |v| v.preview),
                Request::Level => {
                    for v in &voices {
                        v.output.set_volume(gain)
                    }
                }
                Request::Play(id, preview) => {
                    // The stream stays on the device it opened, so follow the
                    // system's default output when it changes (headphones,
                    // a USB device pulled out) instead of playing into it.
                    let now = default_output_name();
                    if device.as_ref().is_some_and(|(name, _)| *name != now) {
                        for v in voices.drain(..) {
                            v.output.stop();
                        }
                        device = None;
                    }
                    if let Err(e) = trigger(&mut voices, id, preview, |stopping| {
                        if device.is_none() {
                            device = Some((
                                now,
                                OutputStreamBuilder::open_default_stream()
                                    .map_err(|e| e.to_string())?,
                            ))
                        }
                        let sink = Sink::connect_new(device.as_ref().unwrap().1.mixer());
                        sink.set_volume(gain);
                        sink.append(Fading::new(
                            Decoder::try_from(Cursor::new(FILES[id].1))
                                .map_err(|e| e.to_string())?,
                            stopping,
                        ));
                        Ok(sink)
                    }) {
                        crate::diag_log(&format!("sound: {e}"))
                    }
                }
            }
        }
    });
}
#[test]
fn playback() {
    let mut voices = vec![];
    let play = |voices: &mut Vec<Voice<_>>, id, preview| {
        trigger(voices, id, preview, |flag| {
            Ok(Fading::new(
                rodio::buffer::SamplesBuffer::new(2, 1000, vec![1.; 256]),
                flag,
            ))
        })
        .unwrap();
    };
    for id in [0, 5, 5, 1, 3, 3, 1, 1] {
        play(&mut voices, id, false);
    }
    let active = |voices: &[Voice<_>]| {
        voices
            .iter()
            .filter(|v| !v.stopping.load(Ordering::Relaxed))
            .map(|v| v.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(active(&voices), [5, 5, 3, 1]);
    for i in [0, 3, 4] {
        let samples: Vec<_> = voices[i].output.by_ref().collect();
        assert_eq!(samples.len(), 120);
        assert_eq!(&samples[58..60], &[0.5, 0.5]);
        assert_eq!(samples[119], 0.);
    }
    play(&mut voices, 0, true);
    assert_eq!(active(&voices), [0]);
    play(&mut voices, 5, false);
    stop(&voices, |v| v.preview);
    assert_eq!(active(&voices), [5]);
    play(&mut voices, 0, true);
    play(&mut voices, 0, true);
    assert!(active(&voices).is_empty());
}
#[test]
fn decode_all_sounds() {
    for (name, data) in FILES {
        assert!(
            Decoder::try_from(Cursor::new(*data))
                .unwrap()
                .any(|sample| sample.abs() > 0.001),
            "{name}"
        );
    }
}

fn default_output_name() -> Option<String> {
    rodio::cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
}
