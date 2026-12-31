//! Plays a song or playlist of the Apple Music library, or a Spotify song, album or playlist.
//!
//! macOS: AppleScript through `/usr/bin/osascript`. Song data is only ever passed as arguments,
//! never put into the script text. The first use asks for the Automation permission.

use crate::config::{MusicKind, MusicService, validate_music};
use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const SEARCH_MAX: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Song {
    pub kind: MusicKind,
    pub id: String,
    pub name: String,
    pub artist: String,
}

const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';

/// Parses `id US name US artist [US "playlist"] RS …` as printed by the scripts; broken records are skipped.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_songs(out: &str) -> Vec<Song> {
    out.split(RECORD)
        .filter_map(|rec| {
            let mut f = rec.trim_matches(['\r', '\n']).split(FIELD);
            let (id, name, artist) = (f.next()?, f.next()?, f.next()?);
            let kind = match f.next() {
                Some("playlist") => MusicKind::Playlist,
                _ => MusicKind::Track,
            };
            let id = id.strip_prefix("spotify:track:").unwrap_or(id);
            (!id.is_empty() && !name.is_empty()).then(|| Song {
                kind,
                id: id.into(),
                name: clean(name),
                artist: clean(artist),
            })
        })
        .take(SEARCH_MAX)
        .collect()
}

/// Titles come from other apps: drop control characters and cap the length so they can be saved.
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(crate::config::MUSIC_TEXT_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Builds the Spotify URI (`spotify:<kind>:<id>`) from validated parts.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn spotify_uri(kind: MusicKind, id: &str) -> String {
    let what = match kind {
        MusicKind::Track => "track",
        MusicKind::Album => "album",
        MusicKind::Playlist => "playlist",
    };
    format!("spotify:{what}:{id}")
}

/// Builds the Windows Spotify autoplay URI (`spotify:<kind>:<id>:play`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn spotify_play_uri(kind: MusicKind, id: &str) -> String {
    format!("{}:play", spotify_uri(kind, id))
}

/// Matches Windows SMTC `SourceAppUserModelId` values belonging to the Spotify desktop app
/// (classic installer `Spotify.exe` and Store package `SpotifyAB.SpotifyMusic_*`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn is_spotify_session_id(app_id: &str) -> bool {
    app_id.to_ascii_lowercase().contains("spotify")
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
#[derive(Default)]
struct SpotifyMetadata {
    title: String,
    album: String,
}

/// Compare observations from the same player API. Empty fields and title variants are
/// inconclusive. For albums, track changes tell us nothing about the playback context.
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn spotify_target_changed(
    kind: MusicKind,
    started: &SpotifyMetadata,
    current: &SpotifyMetadata,
) -> bool {
    let (before, now) = match kind {
        MusicKind::Track => (&started.title, &current.title),
        MusicKind::Album => (&started.album, &current.album),
        MusicKind::Playlist => return false,
    };
    let normalize = |value: &str| {
        value
            .chars()
            .map(|c| match c {
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
                _ => c,
            })
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let before = normalize(before);
    let now = normalize(now);
    !before.is_empty() && !now.is_empty() && !before.contains(&now) && !now.contains(&before)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
struct SpotifyPlayback {
    uri: String,
    metadata: SpotifyMetadata,
}

/// Plays it from the start; pauses or resumes when it is already the current one.
pub fn toggle(
    service: MusicService,
    kind: MusicKind,
    id: &str,
    name: &str,
    artist: &str,
) -> Result<(), String> {
    validate_music(service, kind, id, name, artist)?;
    let _front = (service == MusicService::Spotify).then(KeepFront::start);
    imp::toggle(service, kind, id, name, artist)
}

/// Pauses what the service plays; nothing when it does not play (after "試す", 12-21).
/// The player may start only a moment after "試す" asked it, so this looks again for a while.
pub fn pause(service: MusicService) -> Result<(), String> {
    const TRIES: u32 = 15;
    for _ in 0..TRIES {
        if imp::pause(service)? {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(()) // it never played: nothing to stop
}

/// Counts the watches, so that only the newest one hands the front back.
static WATCH: AtomicU64 = AtomicU64::new(0);

/// Spotify comes to the front when it starts a song. While this lives and for a moment after,
/// the front goes back to the app that was in use, so a song can be put on without leaving it.
struct KeepFront(Arc<AtomicBool>);

impl KeepFront {
    fn start() -> Self {
        let done = Arc::new(AtomicBool::new(false));
        // Started from Spotify itself: there is nowhere to go back to.
        if let Some(app) = crate::menus::frontmost_app().filter(|a| !is_spotify(a)) {
            // On macOS the script waits for Spotify to start; on Windows the request returns at once.
            let starting = cfg!(target_os = "windows") && !crate::menus::is_app_running("Spotify");
            let watch = Duration::from_secs(if starting { 10 } else { 2 });
            let done = Arc::clone(&done);
            let mine = WATCH.fetch_add(1, Ordering::Relaxed) + 1;
            std::thread::spawn(move || hand_back_front(app, &done, watch, mine));
        }
        Self(done)
    }
}

impl Drop for KeepFront {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn is_spotify(app: &str) -> bool {
    crate::config::normalize_app_id(app) == "spotify"
}

/// True when Spotify took the front from `app`. When the person moved on to another app, that
/// becomes the one to go back to.
fn spotify_took_front(front: Option<String>, app: &mut String) -> bool {
    match front {
        Some(f) if is_spotify(&f) => true,
        Some(f) => {
            *app = f;
            false
        }
        None => false,
    }
}

/// Ends `watch` after `done`, which always comes because playing has its own timeout.
fn hand_back_front(mut app: String, done: &AtomicBool, watch: Duration, mine: u64) {
    let mut tries = 0;
    let mut until = None;
    while tries < 2
        && WATCH.load(Ordering::Relaxed) == mine
        && until.is_none_or(|t| Instant::now() < t)
    {
        if until.is_none() && done.load(Ordering::Relaxed) {
            until = Some(Instant::now() + watch);
        }
        if spotify_took_front(crate::menus::frontmost_app(), &mut app) {
            tries += 1;
            if let Err(e) = crate::menus::activate_app(&app) {
                eprintln!("Patty: could not go back from Spotify: {e}");
            }
            // Let the switch show first, so that one steal is not answered twice.
            std::thread::sleep(Duration::from_millis(300));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Playlists and songs of the Apple Music library matching `query`.
pub fn search(query: &str) -> Result<Vec<Song>, String> {
    let q = clean(query);
    if q.is_empty() {
        return Ok(Vec::new());
    }
    imp::search(&q)
}

/// The song the service is on now, playing or paused.
pub fn current(service: MusicService) -> Result<Song, String> {
    imp::current(service)
}

/// The song that plays, for the screen of the FM-1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Playing {
    pub service: MusicService,
    pub id: String,
    pub name: String,
    /// Its cover: a link to the servers of Spotify, or a data URL. None when it has none, or when
    /// it is the song that was already known.
    pub art: Option<String>,
}

/// The side of a cover that does not come as a link.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
const COVER: u32 = 240;

/// `0 or 1 US id US name [US link]`: whether it plays now (or is paused), and the song.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_playing(service: MusicService, out: &str) -> Option<(bool, Playing)> {
    let mut f = out.trim_end_matches(['\r', '\n']).split(FIELD);
    let (on, id, name) = (f.next()?, f.next()?, f.next()?);
    let art = f.next().filter(|link| is_cover_link(link)).map(Into::into);
    (!id.is_empty()).then(|| {
        (
            on == "1",
            Playing {
                service,
                id: id.into(),
                name: clean(name),
                art,
            },
        )
    })
}

/// Only what the page is allowed to load (see the CSP).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_cover_link(link: &str) -> bool {
    link.strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(host, _)| {
            host.strip_suffix(".scdn.co").is_some_and(|name| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
        })
}

/// The picture in Base64, made small.
#[cfg(any(test, target_os = "macos"))]
fn parse_cover(out: &str) -> Option<String> {
    let bytes = crate::icons::base64_decode(out.trim()).ok()?;
    read_cover(&bytes, &MAX_EMBEDDED_COVER)
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn encode_cover(image: image::DynamicImage) -> Option<String> {
    let small = image
        .resize_to_fill(COVER, COVER, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&small)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        crate::icons::base64_encode(&jpeg)
    ))
}

/// The largest cover that is read, for weak computers.
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
struct CoverLimits {
    bytes: u64,
    side: u32,
    alloc: u64,
}

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;

/// What people put in their own files is often 3000 pixels wide.
#[cfg(any(test, target_os = "macos"))]
const MAX_EMBEDDED_COVER: CoverLimits = CoverLimits {
    bytes: 16 * 1024 * 1024,
    side: 4096,
    alloc: 80 * 1024 * 1024,
};

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
fn spotify_cover(bytes: &[u8]) -> Option<String> {
    read_cover(
        bytes,
        &CoverLimits {
            bytes: MAX_COVER_BYTES,
            side: 2048,
            alloc: 32 * 1024 * 1024,
        },
    )
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn read_cover(bytes: &[u8], most: &CoverLimits) -> Option<String> {
    if bytes.is_empty() || bytes.len() as u64 > most.bytes {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(most.side);
    limits.max_image_height = Some(most.side);
    limits.max_alloc = Some(most.alloc);
    reader.limits(limits);
    encode_cover(reader.decode().ok()?)
}

#[cfg(any(test, target_os = "windows"))]
fn spotify_track_id(title: &str, artist: &str, album: &str) -> String {
    // Length prefixes make the tuple unambiguous even when fields contain separators.
    format!(
        "spotify:{}:{title}{}:{artist}{}:{album}",
        title.len(),
        artist.len(),
        album.len()
    )
}

#[cfg(any(test, target_os = "windows"))]
fn queue_music_change(sender: &std::sync::mpsc::SyncSender<()>) {
    // A full slot already represents every change waiting to be delivered.
    let _ = sender.try_send(());
}

#[cfg(target_os = "windows")]
pub use imp::{stop_watch, watch_windows};

/// Read only Spotify artwork URLs supplied by the player.
#[cfg(target_os = "macos")]
fn download_cover(link: &str) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    if !is_cover_link(link) {
        return None;
    }
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--globoff",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--max-time",
            "8",
            "--max-filesize",
            &MAX_COVER_BYTES.to_string(),
            "--",
            link,
        ])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()?
        .take(MAX_COVER_BYTES + 1)
        .read_to_end(&mut bytes);
    let success = child.wait().ok()?.success();
    if success && read.is_ok() {
        spotify_cover(&bytes)
    } else {
        None
    }
}

/// What plays now, or else what is paused. `known`: the song whose cover need not be read again.
pub fn playing(known: Option<&str>) -> Result<(Option<Playing>, bool), String> {
    let song = imp::playing(known)?;
    #[cfg(target_os = "macos")]
    if let Some(mut playing) = song {
        let mut retry = false;
        if let Some(link) = playing.art.as_deref().filter(|a| is_cover_link(a)) {
            playing.art = download_cover(link);
            retry = playing.art.is_none();
        }
        return Ok((Some(playing), retry));
    }
    Ok((song, false))
}

/// Turns shuffle on or off in the player that plays, or else in the one that is open.
pub fn shuffle() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return imp::shuffle();
    #[cfg(not(target_os = "macos"))]
    Err(crate::i18n::t("シャッフルはMacだけで使用できます").into())
}

/// Turns repeat on or off, in the same player as `shuffle`. On, it is all the songs that repeat: Spotify can be asked
/// for nothing else.
pub fn repeat() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return imp::repeat();
    #[cfg(not(target_os = "macos"))]
    Err(crate::i18n::t("リピートはMacだけで使用できます").into())
}

/// Calls `changed` whenever another song starts, or one is paused or ends.
#[cfg(target_os = "macos")]
pub fn watch(changed: impl Fn() + Send + Sync + 'static) {
    watcher::watch(Box::new(changed));
}

#[cfg(target_os = "macos")]
mod watcher {
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_foundation::{
        NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior,
        NSObject, NSObjectProtocol, NSString,
    };
    use std::sync::OnceLock;

    static CHANGED: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this type has no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "PattyMusicWatcher"]
        struct Watcher;

        unsafe impl NSObjectProtocol for Watcher {}

        impl Watcher {
            #[unsafe(method(changed:))]
            fn changed(&self, _note: &NSNotification) {
                if let Some(changed) = CHANGED.get() {
                    changed();
                }
            }
        }
    );

    pub fn watch(changed: Box<dyn Fn() + Send + Sync>) {
        let Some(mtm) = MainThreadMarker::new() else {
            eprintln!("Patty: music can only be watched from the main thread");
            return;
        };
        if CHANGED.set(changed).is_err() {
            return;
        }
        let watcher: Retained<Watcher> = unsafe { msg_send![Watcher::alloc(mtm), init] };
        let center = NSDistributedNotificationCenter::defaultCenter();
        for name in [
            "com.spotify.client.PlaybackStateChanged",
            "com.apple.Music.playerInfo",
        ] {
            // Also while another app is in front.
            unsafe {
                center.addObserver_selector_name_object_suspensionBehavior(
                    &watcher,
                    sel!(changed:),
                    Some(&NSString::from_str(name)),
                    None,
                    NSNotificationSuspensionBehavior::DeliverImmediately,
                );
            }
        }
        // The notification center does not keep it.
        std::mem::forget(watcher);
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{
        MusicKind, MusicService, Playing, SEARCH_MAX, Song, SpotifyMetadata, SpotifyPlayback,
        parse_songs, spotify_target_changed, spotify_uri,
    };
    use crate::i18n::t;
    use crate::tf;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// Long enough to answer the permission dialog on the first use.
    const TIMEOUT: Duration = Duration::from_secs(60);

    static LAST_CONTEXT: Mutex<Option<SpotifyPlayback>> = Mutex::new(None);

    const PAUSE_SPOTIFY: &str = r#"
on run
    if application id "com.spotify.client" is running then
        tell application id "com.spotify.client"
            if player state is playing then
                pause
                return "1"
            end if
        end tell
    end if
end run
"#;

    const PAUSE_APPLE: &str = r#"
on run
    if application id "com.apple.Music" is running then
        tell application id "com.apple.Music"
            if player state is playing then
                pause
                return "1"
            end if
        end tell
    end if
end run
"#;

    /// True when it played and was paused.
    pub fn pause(service: MusicService) -> Result<bool, String> {
        let script = match service {
            MusicService::Spotify => PAUSE_SPOTIFY,
            MusicService::AppleMusic => PAUSE_APPLE,
        };
        Ok(run(service, script, &[])?.trim() == "1")
    }

    const SPOTIFY_ALBUM: &str = r#"
on run
    if application id "com.spotify.client" is running then
        tell application id "com.spotify.client"
            try
                set currentAlbumName to album of current track
                if currentAlbumName is not missing value then return currentAlbumName
            end try
        end tell
    end if
    return ""
end run
"#;

    const TOGGLE_APPLE: &str = r#"
on run argv
    set {wantedId, wantedName, wantedArtist} to argv
    tell application id "com.apple.Music"
        set hit to missing value
        try
            set hit to (first track of library playlist 1 whose persistent ID is wantedId)
        end try
        if hit is missing value then
            repeat with t in (search library playlist 1 for wantedName)
                if (name of t) is wantedName and (artist of t) is wantedArtist then
                    set hit to contents of t
                    exit repeat
                end if
            end repeat
        end if
        if hit is missing value then error "PATTY_NOT_FOUND"
        set sameSong to false
        try
            set sameSong to (persistent ID of current track) is (persistent ID of hit)
        end try
        if sameSong and player state is playing then
            pause
        else if sameSong and player state is paused then
            play
        else
            play hit once true
        end if
    end tell
end run
"#;

    const TOGGLE_APPLE_PLAYLIST: &str = r#"
on run argv
    set {wantedId, wantedName} to argv
    tell application id "com.apple.Music"
        set hit to missing value
        try
            set hit to (first playlist whose persistent ID is wantedId)
        on error
            try
                set hit to (first user playlist whose name is wantedName)
            end try
        end try
        if hit is missing value then error "PATTY_NOT_FOUND"
        set sameList to false
        try
            set sameList to (persistent ID of current playlist) is (persistent ID of hit)
        end try
        if sameList and player state is playing then
            pause
        else if sameList and player state is paused then
            play
        else
            play hit
        end if
    end tell
end run
"#;

    /// argv: URI, then "track", "album" (start and observe), "same" or "other".
    const TOGGLE_SPOTIFY: &str = r#"
on run argv
    set {wanted, mode} to argv
    set wasRunning to application id "com.spotify.client" is running
    tell application id "com.spotify.client"
        if not wasRunning then
            launch
            repeat 40 times
                delay 0.25
                try
                    get player state
                    exit repeat
                end try
            end repeat
        else
            set sameSong to mode is "same"
            if mode is "track" then
                try
                    set sameSong to (spotify url of current track) is wanted
                end try
            end if
            if sameSong and player state is playing then
                pause
                return
            else if sameSong and player state is paused then
                play
                return
            end if
        end if
        set initialUrl to ""
        if not wasRunning or mode is "album" then
            try
                set initialUrl to spotify url of current track
            end try
        end if
        play track wanted
        if not wasRunning or mode is "album" then
            -- Right after launch Spotify can drop the first request.
            -- Poll briefly and stop retrying as soon as playback starts (or if the user paused it).
            set playbackAttempts to 5
            if wasRunning then set playbackAttempts to 1
            repeat with playbackAttempt from 1 to playbackAttempts
                set playbackSeen to false
                repeat 4 times
                    delay 0.25
                    try
                        set curState to player state
                        set curUrl to ""
                        try
                            set curUrl to spotify url of current track
                        end try
                        set matched to (mode is not "track" or curUrl is wanted)
                        if mode is "album" then
                            set playbackSeen to (curState is playing or curState is paused)
                            if playbackSeen and curUrl starts with "spotify:track:" and curUrl is not initialUrl then
                                set currentAlbumName to album of current track
                                if currentAlbumName is not missing value then return currentAlbumName
                            end if
                        else
                            if curState is playing and matched then return
                            if curState is paused and matched and curUrl is not "" and curUrl is not initialUrl then return
                        end if
                    end try
                end repeat
                if playbackSeen then exit repeat
                if not wasRunning and (mode is not "album" or playbackAttempt < playbackAttempts) then play track wanted
            end repeat
        end if
    end tell
    return ""
end run
"#;

    const SEARCH_APPLE: &str = r#"
on run argv
    set {q, maxText} to argv
    set maxCount to maxText as integer
    set US to character id 31
    set RS to character id 30
    set out to ""
    set n to 0
    tell application id "com.apple.Music"
        repeat with p in (user playlists whose name contains q and special kind is none)
            set out to out & (persistent ID of p) & US & (name of p) & US & US & "playlist" & RS
            set n to n + 1
            if n is maxCount then return out
        end repeat
        repeat with t in (search library playlist 1 for q)
            set out to out & (persistent ID of t) & US & (name of t) & US & (artist of t) & RS
            set n to n + 1
            if n is maxCount then exit repeat
        end repeat
    end tell
    return out
end run
"#;

    const CURRENT_APPLE: &str = r#"
on run
    if application id "com.apple.Music" is not running then error "PATTY_NO_CURRENT"
    tell application id "com.apple.Music"
        if player state is stopped then error "PATTY_NO_CURRENT"
        set pid to persistent ID of current track
        try
            get (first track of library playlist 1 whose persistent ID is pid)
        on error
            error "PATTY_NOT_FOUND"
        end try
        return pid & (character id 31) & (name of current track) & (character id 31) & (artist of current track)
    end tell
end run
"#;

    const CURRENT_SPOTIFY: &str = r#"
on run
    if application id "com.spotify.client" is not running then error "PATTY_NO_CURRENT"
    tell application id "com.spotify.client"
        if player state is stopped then error "PATTY_NO_CURRENT"
        return (spotify url of current track) & (character id 31) & (name of current track) & (character id 31) & (artist of current track)
    end tell
end run
"#;

    /// `player(pid)` gives what reads one property, or sets it when given a value, and `tell` what runs a command, named by its codes in the dictionary of the app (`sdef`).
    /// The events are made by hand: `Application(pid)`, like every script that names the app, opens it again when it
    /// is quitting just then, and one that quits tells of a change of its song.
    const PLAYER: &str = r#"
ObjC.import('Foundation');
const D = $.NSAppleEventDescriptor;
const code = s => [...s].reduce((n, c) => n * 256 + c.charCodeAt(0), 0);
const part = (want, form, seld, from) => {
    const spec = D.recordDescriptor;
    spec.setDescriptorForKeyword(D.descriptorWithTypeCode(code(want)), code('want'));
    spec.setDescriptorForKeyword(D.descriptorWithEnumCode(code(form)), code('form'));
    spec.setDescriptorForKeyword(seld, code('seld'));
    spec.setDescriptorForKeyword(from, code('from'));
    return spec.coerceToDescriptorType(code('obj '));
};
const prop = (name, from = D.nullDescriptor) => part('prop', 'prop', D.descriptorWithTypeCode(code(name)), from);
const TRACK = prop('pTrk');
const COVER = part('cArt', 'indx', D.descriptorWithInt32(1), TRACK);
const tell = (pid, name, params = {}) => {
    const target = D.descriptorWithProcessIdentifier(Number(pid));
    const event = D.appleEventWithEventClassEventIDTargetDescriptorReturnIDTransactionID(
        code(name.slice(0, 4)), code(name.slice(4)), target, -1, 0);
    for (const key in params) event.setParamDescriptorForKeyword(params[key], code(key));
    const error = $(); // with Ref() osascript crashes when the app is gone
    const reply = event.sendEventWithOptionsTimeoutError($.NSAppleEventSendWaitForReply, 60, error);
    if (reply.isNil()) throw new Error(`${name}: (${error.code})`);
    const failed = reply.paramDescriptorForKeyword(code('errn'));
    if (!failed.isNil() && failed.int32Value) throw new Error(`${name}: (${failed.int32Value})`);
    return reply.paramDescriptorForKeyword(code('----'));
};
const player = pid => (name, from, value) =>
    tell(pid, value ? 'coresetd' : 'coregetd', { '----': prop(name, from), ...(value && { data: value }) });
const text = value => (value.isNil() ? '' : value.stringValue.js ?? '');
const maybe = ask => {
    try {
        return ask();
    } catch (e) {
        if (/\(-(1728|1719)\)$/.test(e.message)) return $();
        throw e;
    }
};
const playing = get => {
    const state = get('pPlS').enumCodeValue;
    return state === code('kPSS') ? null : state === code('kPSP') ? '1' : '0';
};
"#;

    const PLAYING_APPLE: &str = r#"
function run([pid]) {
    const get = player(pid), on = playing(get);
    return on === null ? '' : [on, text(get('pPIS', TRACK)), text(get('pnam', TRACK))].join('\x1f');
}
"#;

    const PLAYING_SPOTIFY: &str = r#"
function run([pid]) {
    const get = player(pid), on = playing(get);
    if (on === null) return '';
    return [on, text(get('ID  ', TRACK)), text(get('pnam', TRACK)), text(maybe(() => get('aUrl', TRACK)))].join('\x1f');
}
"#;

    /// In Base64. Nothing without a cover, or when another song plays by now; that one is told of too.
    const COVER_APPLE: &str = r#"
function run([pid, id, most]) {
    const MOST = Number(most), get = player(pid), same = () => text(get('pPIS', TRACK)) === id;
    if (!same()) return '';
    const cover = maybe(() => get('pRaw', COVER));
    return !cover.isNil() && cover.data.length <= MOST && same() ? cover.data.base64EncodedStringWithOptions(0).js : '';
}
"#;

    /// Turns the property `name` of the app on or off.
    const SWITCH: &str = r#"
function run([pid, name]) {
    const app = player(pid);
    app(name, undefined, D.descriptorWithBoolean(!app(name).booleanValue));
    return '';
}
"#;

    /// Repeating the one song counts as on.
    const REPEAT_APPLE: &str = r#"
function run([pid]) {
    const app = player(pid), off = code('kRpO');
    app('pRpt', undefined, D.descriptorWithEnumCode(app('pRpt').enumCodeValue === off ? code('kAll') : off));
    return '';
}
"#;

    #[cfg(test)]
    pub(super) fn player_scripts() -> Vec<String> {
        [
            PLAYING_APPLE,
            PLAYING_SPOTIFY,
            COVER_APPLE,
            SWITCH,
            REPEAT_APPLE,
        ]
        .iter()
        .map(|script| format!("{PLAYER}{script}"))
        .collect()
    }

    #[cfg(test)]
    pub(super) const ALL_SCRIPTS: &[(&str, &str, &str)] = &[
        ("TOGGLE_APPLE", "com.apple.Music", TOGGLE_APPLE),
        (
            "TOGGLE_APPLE_PLAYLIST",
            "com.apple.Music",
            TOGGLE_APPLE_PLAYLIST,
        ),
        ("SEARCH_APPLE", "com.apple.Music", SEARCH_APPLE),
        ("CURRENT_APPLE", "com.apple.Music", CURRENT_APPLE),
        ("TOGGLE_SPOTIFY", "com.spotify.client", TOGGLE_SPOTIFY),
        ("CURRENT_SPOTIFY", "com.spotify.client", CURRENT_SPOTIFY),
        ("SPOTIFY_ALBUM", "com.spotify.client", SPOTIFY_ALBUM),
    ];

    fn label(service: MusicService) -> &'static str {
        match service {
            MusicService::AppleMusic => t("ミュージック"),
            MusicService::Spotify => "Spotify",
        }
    }

    pub(super) fn explain(service: MusicService, stderr: &str) -> String {
        let app = label(service);
        if stderr.contains("PATTY_NOT_FOUND") {
            t("この曲はライブラリに見つかりません").into()
        } else if stderr.contains("PATTY_NO_CURRENT") {
            tf!("{app}で曲が再生されていません"; app = app)
        } else if stderr.contains("-1743") {
            tf!("システム設定の「プライバシーとセキュリティ > オートメーション」で、Pattyに{app}を許可してください"; app = app)
        } else if stderr.contains("-1728") && stderr.contains("application id") {
            tf!("{app}が見つかりません"; app = app)
        } else {
            tf!("{app}を操作できませんでした: {}", stderr.trim(); app = app)
        }
    }

    fn run(service: MusicService, script: &str, args: &[&str]) -> Result<String, String> {
        run_in("AppleScript", service, script, args)
    }

    /// One of the scripts in JavaScript. Nothing when the app quit while it was asked.
    fn ask(service: MusicService, script: &str, pid: i32, args: &[&str]) -> Result<String, String> {
        let pid_text = pid.to_string();
        let args: Vec<_> = std::iter::once(pid_text.as_str())
            .chain(args.iter().copied())
            .collect();
        match run_in("JavaScript", service, &format!("{PLAYER}{script}"), &args) {
            Err(_) if process(service) != Some(pid) => Ok(String::new()),
            answer => answer,
        }
    }

    fn run_in(
        language: &str,
        service: MusicService,
        script: &str,
        args: &[&str],
    ) -> Result<String, String> {
        let failed = || tf!("{}を操作できませんでした", label(service));
        let mut child = Command::new("/usr/bin/osascript")
            .args(["-l", language, "-e", script, "--"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                eprintln!("Patty: osascript did not start: {e}");
                failed()
            })?;
        // Read on threads so a long reply cannot fill the pipe and stall the child.
        let drain = |pipe: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let read = pipe.map_or(Ok(0), |mut p| p.read_to_end(&mut buf));
                read.map(|_| String::from_utf8_lossy(&buf).into_owned())
            })
        };
        let out = drain(child.stdout.take().map(|p| Box::new(p) as _));
        let err = drain(child.stderr.take().map(|p| Box::new(p) as _));
        let deadline = Instant::now() + TIMEOUT;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(tf!("{}から応答がありません", label(service)));
                }
                Err(e) => {
                    eprintln!("Patty: osascript could not be waited for: {e}");
                    return Err(failed());
                }
            }
        };
        let text = |h: std::thread::JoinHandle<std::io::Result<String>>| match h.join() {
            Ok(Ok(s)) => Ok(s),
            Ok(Err(e)) => {
                eprintln!("Patty: the answer of osascript could not be read: {e}");
                Err(failed())
            }
            Err(_) => Err(failed()),
        };
        let (out, err) = (text(out)?, text(err)?);
        if status.success() {
            Ok(out)
        } else {
            Err(explain(service, &err))
        }
    }

    pub fn toggle(
        service: MusicService,
        kind: MusicKind,
        id: &str,
        name: &str,
        artist: &str,
    ) -> Result<(), String> {
        if service == MusicService::AppleMusic {
            return match kind {
                MusicKind::Playlist => run(service, TOGGLE_APPLE_PLAYLIST, &[id, name]),
                _ => run(service, TOGGLE_APPLE, &[id, name, artist]),
            }
            .map(|_| ());
        }
        let uri = spotify_uri(kind, id);
        let mut last = LAST_CONTEXT.lock().unwrap_or_else(|p| p.into_inner());
        let repeated = last.as_ref().filter(|last| last.uri == uri);
        let mode = match (kind, repeated) {
            (MusicKind::Track, _) => "track",
            (MusicKind::Album, previous) => {
                let changed = previous.is_some_and(|previous| {
                    if previous.metadata.album.trim().is_empty() {
                        return false;
                    }
                    let album = run(service, SPOTIFY_ALBUM, &[]).unwrap_or_default();
                    let current = SpotifyMetadata {
                        album,
                        ..Default::default()
                    };
                    spotify_target_changed(kind, &previous.metadata, &current)
                });
                if previous.is_none() || changed {
                    "album"
                } else {
                    "same"
                }
            }
            (MusicKind::Playlist, Some(_)) => "same",
            (MusicKind::Playlist, None) => "other",
        };
        let out = run(service, TOGGLE_SPOTIFY, &[&uri, mode])?;
        match mode {
            "track" => *last = None,
            "same" => {}
            _ => {
                let album = out.trim_end_matches(['\r', '\n']);
                if repeated.is_some() && album.trim().is_empty() {
                    return Ok(());
                }
                let metadata = SpotifyMetadata {
                    album: album.into(),
                    ..Default::default()
                };
                *last = Some(SpotifyPlayback { uri, metadata });
            }
        }
        Ok(())
    }

    pub fn search(query: &str) -> Result<Vec<Song>, String> {
        let max = SEARCH_MAX.to_string();
        run(MusicService::AppleMusic, SEARCH_APPLE, &[query, &max]).map(|s| parse_songs(&s))
    }

    pub fn current(service: MusicService) -> Result<Song, String> {
        let script = match service {
            MusicService::AppleMusic => CURRENT_APPLE,
            MusicService::Spotify => CURRENT_SPOTIFY,
        };
        let out = run(service, script, &[])?;
        parse_songs(&out)
            .pop()
            .filter(|s| super::validate_music(service, s.kind, &s.id, &s.name, &s.artist).is_ok())
            .ok_or_else(|| t("この曲は割り当てられません").to_string())
    }

    /// The process of the app. A script would open one that is closed.
    fn process(service: MusicService) -> Option<i32> {
        let id = match service {
            MusicService::AppleMusic => "com.apple.Music",
            MusicService::Spotify => "com.spotify.client",
        };
        // Not `runningApplicationsWithBundleIdentifier`: inside the app it soon finds nothing.
        objc2::rc::autoreleasepool(|_| {
            objc2_app_kit::NSWorkspace::sharedWorkspace()
                .runningApplications()
                .iter()
                .find(|app| {
                    !app.isTerminated()
                        && app.bundleIdentifier().is_some_and(|b| b.to_string() == id)
                })
                .map(|app| app.processIdentifier())
        })
    }

    pub fn playing(known: Option<&str>) -> Result<Option<Playing>, String> {
        let (mut paused, mut failed) = (None, None);
        let mut found = None;
        for (service, script) in [
            (MusicService::Spotify, PLAYING_SPOTIFY),
            (MusicService::AppleMusic, PLAYING_APPLE),
        ] {
            let Some(pid) = process(service) else {
                continue;
            };
            match ask(service, script, pid, &[]) {
                Ok(out) => match super::parse_playing(service, &out) {
                    Some((true, song)) => {
                        found = Some((pid, song));
                        break;
                    }
                    Some((false, song)) => paused = paused.or(Some((pid, song))),
                    None => {}
                },
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        let Some((pid, mut song)) = found.or(paused) else {
            return failed.map_or(Ok(None), Err);
        };
        if known == Some(song.id.as_str()) {
            song.art = None;
        } else if song.service == MusicService::AppleMusic {
            let most = super::MAX_EMBEDDED_COVER.bytes.to_string();
            // The name is shown without it too.
            song.art = match ask(song.service, COVER_APPLE, pid, &[&song.id, &most]) {
                Ok(out) => super::parse_cover(&out),
                Err(e) => {
                    eprintln!("Patty: could not read the cover: {e}");
                    None
                }
            };
        }
        Ok(Some(song))
    }

    pub fn shuffle() -> Result<(), String> {
        let (service, pid) = player_to_ask()?;
        let name = match service {
            MusicService::Spotify => "pShu",
            MusicService::AppleMusic => "pShE",
        };
        ask(service, SWITCH, pid, &[name]).map(|_| ())
    }

    pub fn repeat() -> Result<(), String> {
        let (service, pid) = player_to_ask()?;
        match service {
            MusicService::Spotify => ask(service, SWITCH, pid, &["pRep"]),
            MusicService::AppleMusic => ask(service, REPEAT_APPLE, pid, &[]),
        }
        .map(|_| ())
    }

    /// The player that plays, or else one that is paused, or one that is open.
    fn player_to_ask() -> Result<(MusicService, i32), String> {
        let open: Vec<_> = [
            (MusicService::Spotify, PLAYING_SPOTIFY),
            (MusicService::AppleMusic, PLAYING_APPLE),
        ]
        .into_iter()
        .filter_map(|(service, playing)| process(service).map(|pid| (service, pid, playing)))
        .collect();
        let state = |(service, pid, playing): &(MusicService, i32, &str)| {
            let out = ask(*service, playing, *pid, &[]).unwrap_or_default();
            super::parse_playing(*service, &out).map(|(on, _)| on)
        };
        let (service, pid, _) = match open[..] {
            [] => return Err(t("Spotifyかミュージックを起動してください").into()),
            [only] => only,
            _ => {
                let states: Vec<_> = open.iter().map(state).collect();
                let at = |wanted| states.iter().position(|s| *s == wanted);
                open[at(Some(true)).or(at(Some(false))).unwrap_or(0)]
            }
        };
        Ok((service, pid))
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{
        MAX_COVER_BYTES, Playing, clean, queue_music_change, spotify_cover, spotify_track_id,
    };
    use super::{
        MusicKind, MusicService, Song, SpotifyMetadata, SpotifyPlayback, is_spotify_session_id,
        spotify_play_uri, spotify_target_changed, spotify_uri,
    };
    use crate::i18n::t;
    use crate::tf;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    use std::thread;
    use std::time::{Duration, Instant};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
    use windows::Win32::Foundation::E_POINTER;
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

    static LAST_PLAYBACK: Mutex<Option<SpotifyPlayback>> = Mutex::new(None);

    struct ComGuard(bool);
    impl ComGuard {
        fn init() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr == S_OK || hr == S_FALSE {
                Ok(Self(true))
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self(false))
            } else {
                eprintln!("Patty: COM did not start: {hr:?}");
                Err(t("Spotifyを操作できませんでした").into())
            }
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    macro_rules! bounded {
        ($op:expr) => {{
            (|| -> windows::core::Result<_> {
                // windows 0.61 exposes status and an unbounded get(), but no timed wait.
                // Check only an outstanding operation on a worker; media changes use events.
                const STARTED: i32 = 0; // WinRT AsyncStatus::Started
                let op = $op?;
                let deadline = Instant::now() + Duration::from_secs(1);
                while op.Status()?.0 == STARTED {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        if let Err(err) = op.Cancel() {
                            eprintln!("Patty: canceling GSMTC operation: {err}");
                        }
                        return Err(windows::core::Error::new(
                            windows::core::HRESULT(0x800705B4_u32 as i32),
                            "GSMTC timed out",
                        ));
                    }
                    thread::sleep(remaining.min(Duration::from_millis(25)));
                }
                op.GetResults()
            })()
        }};
    }

    fn find_spotify_session() -> Option<GlobalSystemMediaTransportControlsSession> {
        let manager =
            bounded!(GlobalSystemMediaTransportControlsSessionManager::RequestAsync()).ok()?;
        spotify_session(&manager).ok().flatten()
    }

    fn spotify_session(
        manager: &GlobalSystemMediaTransportControlsSessionManager,
    ) -> windows::core::Result<Option<GlobalSystemMediaTransportControlsSession>> {
        for session in manager.GetSessions()? {
            // Another one may be closing just now.
            if let Ok(id) = session.SourceAppUserModelId()
                && is_spotify_session_id(&id.to_string_lossy())
            {
                return Ok(Some(session));
            }
        }
        Ok(None)
    }

    fn media_properties(
        session: &GlobalSystemMediaTransportControlsSession,
    ) -> Option<SpotifyMetadata> {
        let props = bounded!(session.TryGetMediaPropertiesAsync()).ok()?;
        Some(SpotifyMetadata {
            title: props.Title().unwrap_or_default().to_string_lossy(),
            album: props.AlbumTitle().unwrap_or_default().to_string_lossy(),
        })
    }

    fn try_toggle_spotify_session(session: &GlobalSystemMediaTransportControlsSession) -> bool {
        let Ok(info) = session.GetPlaybackInfo() else {
            return false;
        };
        let Ok(status) = info.PlaybackStatus() else {
            return false;
        };
        match status {
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                bounded!(session.TryPauseAsync()).unwrap_or(false)
            }
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                bounded!(session.TryPlayAsync()).unwrap_or(false)
            }
            _ => false,
        }
    }

    /// True when it played and was paused.
    pub fn pause(service: MusicService) -> Result<bool, String> {
        if service == MusicService::AppleMusic {
            return Ok(true); // never played here: nothing to wait for
        }
        let _com = ComGuard::init()?;
        let Some(session) = find_spotify_session() else {
            return Ok(false);
        };
        let playing = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        if playing {
            bounded!(session.TryPauseAsync())
                .map_err(|e| tf!("Spotifyを一時停止できませんでした: {e}"; e = e))?;
        }
        Ok(playing)
    }

    pub fn toggle(
        service: MusicService,
        kind: MusicKind,
        id: &str,
        _name: &str,
        _artist: &str,
    ) -> Result<(), String> {
        if service == MusicService::AppleMusic {
            return Err(t("Apple Musicの再生はMacだけで使用できます").into());
        }
        let uri = spotify_uri(kind, id);
        let mut last = LAST_PLAYBACK.lock().unwrap_or_else(|p| p.into_inner());
        let repeated = last.as_ref().filter(|last| last.uri == uri);
        let com = ComGuard::init().ok();
        let session = com.as_ref().and_then(|_| find_spotify_session());
        let before = if kind == MusicKind::Playlist {
            None
        } else {
            session.as_ref().and_then(media_properties)
        };
        if let (Some(previous), Some(session)) = (repeated, &session)
            && !before
                .as_ref()
                .is_some_and(|now| spotify_target_changed(kind, &previous.metadata, now))
            && try_toggle_spotify_session(session)
        {
            return Ok(());
        }
        let play_uri = spotify_play_uri(kind, id);
        crate::sender::open_target_windows(&play_uri)?;
        let mut observed = None;
        if kind != MusicKind::Playlist && com.is_some() && (session.is_none() || before.is_some()) {
            // ShellExecute returns before Spotify switches tracks. Do not record the old item.
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(150));
                let next = session
                    .as_ref()
                    .and_then(media_properties)
                    .or_else(|| find_spotify_session().as_ref().and_then(media_properties));
                if let Some(next) = next
                    && before.as_ref().map_or_else(
                        || match kind {
                            MusicKind::Track => !next.title.trim().is_empty(),
                            MusicKind::Album => !next.album.trim().is_empty(),
                            MusicKind::Playlist => false,
                        },
                        |before| spotify_target_changed(kind, before, &next),
                    )
                {
                    observed = Some(next);
                    break;
                }
            }
        }
        if let Some(metadata) = observed {
            *last = Some(SpotifyPlayback { uri, metadata });
        } else if repeated.is_none() {
            *last = Some(SpotifyPlayback {
                uri,
                metadata: SpotifyMetadata::default(),
            });
        }
        Ok(())
    }

    pub fn search(_: &str) -> Result<Vec<Song>, String> {
        Err(t("Apple Musicの検索はMacだけで使用できます").into())
    }

    pub fn current(_: MusicService) -> Result<Song, String> {
        Err(t("Windowsでは再生中の曲を取得できません").into())
    }

    fn cover(
        props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    ) -> windows::core::Result<Option<String>> {
        let thumbnail = match props.Thumbnail() {
            Ok(thumbnail) => thumbnail,
            Err(err) if err.code() == E_POINTER => return Ok(None),
            Err(err) => return Err(err),
        };
        let stream = bounded!(thumbnail.OpenReadAsync())?;
        let size = stream.Size()?;
        if size == 0 || size > MAX_COVER_BYTES {
            return Ok(None);
        }
        let size = size as u32;
        let input = stream.GetInputStreamAt(0)?;
        let buffer =
            bounded!(input.ReadAsync(&Buffer::Create(size)?, size, InputStreamOptions::None))?;
        if buffer.Length()? != size {
            return Ok(None);
        }
        let mut bytes = vec![0; size as usize];
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
        let art = spotify_cover(&bytes);
        if art.is_none() {
            eprintln!("Patty: invalid or oversized Spotify cover");
        }
        Ok(art)
    }

    fn playing_inner(known: Option<&str>) -> windows::core::Result<Option<Playing>> {
        let manager = bounded!(GlobalSystemMediaTransportControlsSessionManager::RequestAsync())?;
        let Some(session) = spotify_session(&manager)? else {
            return Ok(None);
        };
        use GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
        if !matches!(
            session.GetPlaybackInfo()?.PlaybackStatus()?,
            Status::Playing | Status::Paused
        ) {
            return Ok(None);
        }
        let props = bounded!(session.TryGetMediaPropertiesAsync())?;
        let title = props.Title()?.to_string_lossy();
        let name = clean(&title);
        if name.is_empty() {
            return Ok(None);
        }
        let id = spotify_track_id(
            &title,
            &props.Artist()?.to_string_lossy(),
            &props.AlbumTitle()?.to_string_lossy(),
        );
        let art = if known == Some(&id) {
            None
        } else {
            cover(&props).unwrap_or_else(|err| {
                eprintln!("Patty: reading Spotify cover: {err}");
                None
            })
        };
        Ok(Some(Playing {
            service: MusicService::Spotify,
            id,
            name,
            art,
        }))
    }

    pub fn playing(known: Option<&str>) -> Result<Option<Playing>, String> {
        let _com = ComGuard::init()?;
        playing_inner(known).map_err(|err| {
            eprintln!("Patty: reading Spotify playback: {err}");
            t("Spotifyの曲情報を取得できませんでした").into()
        })
    }

    struct Subscription(Box<dyn Fn()>);

    impl Drop for Subscription {
        fn drop(&mut self) {
            (self.0)();
        }
    }

    macro_rules! subscribe {
        ($source:expr, $add:ident, $remove:ident, $sender:expr) => {{
            let source = $source.clone();
            let sender = $sender.clone();
            let token = source.$add(&TypedEventHandler::new(move |_, _| {
                queue_music_change(&sender);
                Ok(())
            }))?;
            Subscription(Box::new(move || {
                if let Err(err) = source.$remove(token) {
                    eprintln!("Patty: removing GSMTC subscription: {err}");
                }
            }))
        }};
    }

    struct Watch {
        stopped: Arc<AtomicBool>,
        sender: mpsc::SyncSender<()>,
        worker: thread::JoinHandle<()>,
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            self.stopped.store(true, Ordering::Release);
            queue_music_change(&self.sender);
        }
    }

    static WATCHER: Mutex<Option<Watch>> = Mutex::new(None);

    pub fn stop_watch() {
        WATCHER.lock().unwrap_or_else(|p| p.into_inner()).take();
    }

    pub fn watch_windows(changed: impl Fn() + Send + 'static) {
        let mut watch = WATCHER.lock().unwrap_or_else(|p| p.into_inner());
        if watch
            .as_ref()
            .is_some_and(|watch| !watch.worker.is_finished())
        {
            return;
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let stopped = Arc::new(AtomicBool::new(false));
        let worker = {
            let sender = sender.clone();
            let stopped = stopped.clone();
            thread::spawn(move || {
                let run = || -> windows::core::Result<()> {
                    let manager =
                        bounded!(GlobalSystemMediaTransportControlsSessionManager::RequestAsync())?;
                    let _current = subscribe!(
                        manager,
                        CurrentSessionChanged,
                        RemoveCurrentSessionChanged,
                        sender
                    );
                    let _sessions =
                        subscribe!(manager, SessionsChanged, RemoveSessionsChanged, sender);
                    let mut current = None;
                    let mut initial = true;
                    let mut subscriptions = None;
                    loop {
                        if stopped.load(Ordering::Acquire) {
                            break;
                        }
                        let next = spotify_session(&manager)?;
                        let notify = initial || next.is_some() || current.is_some();
                        initial = false;
                        if next != current {
                            subscriptions.take();
                            if let Some(session) = &next {
                                subscriptions = Some((
                                    subscribe!(
                                        session,
                                        MediaPropertiesChanged,
                                        RemoveMediaPropertiesChanged,
                                        sender
                                    ),
                                    subscribe!(
                                        session,
                                        PlaybackInfoChanged,
                                        RemovePlaybackInfoChanged,
                                        sender
                                    ),
                                ));
                            }
                            current = next;
                        }
                        if notify {
                            changed();
                        }
                        if receiver.recv().is_err() {
                            break;
                        }
                        // Fixed window so a stream of events cannot defer delivery indefinitely.
                        thread::sleep(Duration::from_millis(100));
                        let _ = receiver.try_recv();
                    }
                    Ok(())
                };
                match ComGuard::init() {
                    Ok(_com) => {
                        if let Err(err) = run() {
                            eprintln!("Patty: watching Spotify: {err}");
                        }
                    }
                    Err(err) => eprintln!("Patty: watching Spotify: {err}"),
                }
            })
        };
        *watch = Some(Watch {
            stopped,
            sender,
            worker,
        });
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::{MusicKind, MusicService, Song};
    use crate::i18n::t;
    use crate::tf;

    const UNSUPPORTED: &str = "曲の再生は、今のところMacだけで使用できます";

    pub fn pause(_: MusicService) -> Result<bool, String> {
        Ok(true)
    }

    pub fn toggle(_: MusicService, _: MusicKind, _: &str, _: &str, _: &str) -> Result<(), String> {
        Err(t(UNSUPPORTED).into())
    }

    pub fn search(_: &str) -> Result<Vec<Song>, String> {
        Err(t(UNSUPPORTED).into())
    }

    pub fn current(_: MusicService) -> Result<Song, String> {
        Err(t(UNSUPPORTED).into())
    }

    pub fn playing(_: Option<&str>) -> Result<Option<super::Playing>, String> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_track_ids_distinguish_each_metadata_field() {
        let id = spotify_track_id("Title", "Artist", "Album");
        assert_eq!(id, spotify_track_id("Title", "Artist", "Album"));
        assert_ne!(id, spotify_track_id("Title", "Artist", "Other"));
        assert_ne!(id, spotify_track_id("Title", "Other", "Album"));
        assert_ne!(id, spotify_track_id("Other", "Artist", "Album"));
        assert_ne!(
            spotify_track_id("a:b", "c", ""),
            spotify_track_id("a", "b:c", "")
        );
    }

    #[test]
    fn spotify_notifications_share_one_pending_slot() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        queue_music_change(&sender);
        queue_music_change(&sender);
        assert_eq!(receiver.try_recv(), Ok(()));
        assert_eq!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );
        queue_music_change(&sender);
        assert_eq!(receiver.try_recv(), Ok(()));
    }

    #[test]
    fn spotify_covers_reject_empty_damaged_and_oversized_images() {
        assert!(spotify_cover(&[]).is_none());
        assert!(spotify_cover(b"broken").is_none());
        assert!(spotify_cover(&vec![0; MAX_COVER_BYTES as usize + 1]).is_none());
        for (width, accepted) in [(32, true), (2049, false)] {
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbImage::new(width, 32)
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            assert_eq!(spotify_cover(png.get_ref()).is_some(), accepted);
        }
    }

    #[test]
    fn what_plays_is_read_with_its_cover() {
        let read = |out: &str| parse_playing(MusicService::Spotify, out);
        let link = "https://i.scdn.co/image/ab67";
        let out = format!("1\u{1f}spotify:track:1\u{1f}A\u{1f}{link}\n");
        let (on, song) = read(&out).unwrap();
        assert!(on);
        assert_eq!((song.name.as_str(), song.art.as_deref()), ("A", Some(link)));
        let (on, song) = read("0\u{1f}x\u{1f}A\u{1f}missing value").unwrap();
        assert!(!on && song.art.is_none());
        assert_eq!(read("\n"), None);
        for bad in [
            "http://i.scdn.co/a",
            "https://scdn.co/a",
            "https://a.com/.scdn.co/",
            "https://a@b.scdn.co/a",
        ] {
            assert!(!is_cover_link(bad), "{bad}");
        }
    }

    #[test]
    fn a_cover_is_read_from_the_printed_data_and_made_small() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(600, 400)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let printed = crate::icons::base64_encode(png.get_ref());
        let url = parse_cover(&format!("{printed}\n")).unwrap();
        let jpeg =
            crate::icons::base64_decode(url.strip_prefix("data:image/jpeg;base64,").unwrap())
                .unwrap();
        let small = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((small.width(), small.height()), (COVER, COVER));
        let mut wide = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(MAX_EMBEDDED_COVER.side + 1, 1)
            .write_to(&mut wide, image::ImageFormat::Png)
            .unwrap();
        let wide = crate::icons::base64_encode(wide.get_ref());
        for bad in ["", "\n", "AAAA", "«»", &wide] {
            assert_eq!(parse_cover(bad), None, "{bad}");
        }
    }

    #[test]
    fn spotify_only_restarts_on_a_known_difference_for_the_assigned_kind() {
        use MusicKind::{Album, Playlist, Track};
        let started = SpotifyMetadata {
            title: "First Song".into(),
            album: "The Album".into(),
        };
        let advanced = SpotifyMetadata {
            title: "Second Song".into(),
            album: "The  ALBUM!".into(),
        };
        let switched = SpotifyMetadata {
            title: "Other Song".into(),
            album: "Another Album".into(),
        };
        let variant = SpotifyMetadata {
            title: "Ｆｉｒｓｔ song!".into(),
            album: "The Album (Deluxe)".into(),
        };
        let missing = SpotifyMetadata::default();
        assert!(spotify_target_changed(Track, &started, &advanced));
        assert!(spotify_target_changed(Album, &started, &switched));
        assert!(!spotify_target_changed(Album, &started, &advanced));
        assert!(!spotify_target_changed(Track, &started, &variant));
        assert!(!spotify_target_changed(Album, &started, &variant));
        assert!(!spotify_target_changed(Album, &missing, &switched));
        assert!(!spotify_target_changed(Track, &started, &missing));
        assert!(!spotify_target_changed(Playlist, &started, &switched));
    }

    #[test]
    fn parses_script_output_and_skips_broken_records() {
        let out = "FA397C5A1F0E0805\u{1f}魔法, \"扉\"\u{1f}a.s.a.\u{1e}broken\u{1e}12B80109E4DE3EFC\u{1f}Dar[K]Wish\u{1f}\u{1e}\n";
        let songs = parse_songs(out);
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].name, "魔法, \"扉\"");
        assert_eq!(songs[1].artist, "");
        let sp = parse_songs("spotify:track:4cOdK2wGLETKBW3PvgPWqT\u{1f}Never\u{1f}Rick\n");
        assert_eq!(sp[0].id, "4cOdK2wGLETKBW3PvgPWqT");
        assert_eq!(sp[0].artist, "Rick");
        assert_eq!(sp[0].kind, MusicKind::Track);
        let pl = parse_songs("FA397C5A1F0E0805\u{1f}作業用\u{1f}\u{1f}playlist\u{1e}\n");
        assert_eq!(pl[0].kind, MusicKind::Playlist);
    }

    #[test]
    fn rejects_bad_ids_before_running_anything() {
        assert!(
            toggle(
                MusicService::Spotify,
                MusicKind::Track,
                "x\" & quit",
                "",
                ""
            )
            .is_err()
        );
        assert!(
            toggle(
                MusicService::AppleMusic,
                MusicKind::Playlist,
                "-e",
                "n",
                "a"
            )
            .is_err()
        );
        assert_eq!(search("  \n ").unwrap(), Vec::new());
    }

    #[test]
    fn builds_spotify_uris_and_matches_windows_session_ids() {
        let id = "4cOdK2wGLETKBW3PvgPWqT";
        assert_eq!(
            spotify_play_uri(MusicKind::Track, id),
            format!("spotify:track:{id}:play")
        );
        assert_eq!(
            spotify_play_uri(MusicKind::Album, id),
            format!("spotify:album:{id}:play")
        );
        assert_eq!(
            spotify_play_uri(MusicKind::Playlist, id),
            format!("spotify:playlist:{id}:play")
        );
        assert!(is_spotify_session_id("Spotify.exe"));
        assert!(is_spotify_session_id(
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
        ));
        assert!(!is_spotify_session_id(
            "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"
        ));
        assert!(!is_spotify_session_id("chrome.exe"));
    }

    #[test]
    fn goes_back_to_the_app_in_use_when_spotify_takes_the_front() {
        let mut app = "CLIP STUDIO PAINT".to_string();
        assert!(!spotify_took_front(None, &mut app));
        assert!(spotify_took_front(Some("Spotify".into()), &mut app));
        assert_eq!(app, "CLIP STUDIO PAINT");
        // Moved on to another app meanwhile: go back there instead.
        assert!(!spotify_took_front(Some("Photoshop".into()), &mut app));
        assert!(spotify_took_front(Some("spotify".into()), &mut app));
        assert_eq!(app, "Photoshop");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn explains_common_script_errors() {
        let e = |s| imp::explain(MusicService::Spotify, s);
        assert!(
            e("script error: application id \"com.spotify.client\" (-1728)")
                .contains("見つかりません")
        );
        assert!(e("execution error: Not authorized (-1743)").contains("オートメーション"));
        assert!(e("PATTY_NO_CURRENT (-2700)").contains("再生されていません"));
    }

    /// Told that nothing has that process, each got as far as sending its first event.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_app_that_is_gone_is_told_apart() {
        for script in imp::player_scripts() {
            let out = std::process::Command::new("/usr/bin/osascript")
                .args([
                    "-l",
                    "JavaScript",
                    "-e",
                    &script,
                    "--",
                    "99999999",
                    "hookPlPs",
                ])
                .output()
                .unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && err.contains("(-600)"), "{err}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn applescripts_compile_with_osacompile() {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::NSString;
        use std::io::Write;
        use std::process::{Command, Stdio};

        let workspace = NSWorkspace::sharedWorkspace();
        let out_path =
            std::env::temp_dir().join(format!("patty-music-syntax-{}.scpt", std::process::id()));
        let mut checked = 0usize;
        for &(name, bundle_id, script) in imp::ALL_SCRIPTS {
            let id = NSString::from_str(bundle_id);
            if workspace
                .URLForApplicationWithBundleIdentifier(&id)
                .is_none()
            {
                continue;
            }
            let _ = std::fs::remove_file(&out_path);
            let mut child = Command::new("/usr/bin/osacompile")
                .args(["-o"])
                .arg(&out_path)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("failed to spawn osacompile");
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(script.as_bytes()).unwrap();
            }
            let output = child.wait_with_output().expect("failed to wait osacompile");
            let _ = std::fs::remove_file(&out_path);
            assert!(
                output.status.success(),
                "{name} failed osacompile: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            checked += 1;
        }
        assert!(
            checked > 0,
            "expected at least com.apple.Music to be installed on macOS"
        );
    }

    /// Plays real songs for a few seconds: `cargo test -- --ignored --nocapture live_playback`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "plays sound in Spotify and Music"]
    fn live_playback() {
        use MusicKind::{Album, Playlist, Track};
        use MusicService::{AppleMusic, Spotify};
        let state = |app: &str| {
            let script = format!(
                "tell application id \"{app}\" to return (player state as text) & \" | \" & (name of current track) & \" | \" & (album of current track) & \" | \" & (player position as text)"
            );
            let out = std::process::Command::new("/usr/bin/osascript")
                .args(["-e", &script])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let press = |what: &str, service, kind, id: &str, name: &str, artist: &str| {
            let app = match service {
                AppleMusic => "com.apple.Music",
                Spotify => "com.spotify.client",
            };
            for n in 1..=3 {
                let t = std::time::Instant::now();
                let r = toggle(service, kind, id, name, artist);
                let took = t.elapsed();
                std::thread::sleep(std::time::Duration::from_millis(2500));
                println!("{what} {n}: {r:?} {took:.1?} {}", state(app));
            }
        };
        press(
            "spotify track",
            Spotify,
            Track,
            "4cOdK2wGLETKBW3PvgPWqT",
            "",
            "",
        );
        println!("current: {:?}", current(Spotify));
        press(
            "spotify album",
            Spotify,
            Album,
            "6N9PS4QXF1D0OWPk0Sxtb4",
            "",
            "",
        );
        press(
            "spotify playlist",
            Spotify,
            Playlist,
            "37i9dQZF1DXcBWIGoYBM5M",
            "",
            "",
        );
        let _ = toggle(Spotify, Playlist, "37i9dQZF1DXcBWIGoYBM5M", "", "");
        let found = search("Dar[K]Wish");
        println!("search: {found:?}");
        if let Some(s) = found.unwrap_or_default().first() {
            press("music track", AppleMusic, Track, &s.id, &s.name, &s.artist);
            println!("current: {:?}", current(AppleMusic));
            press(
                "music by name",
                AppleMusic,
                Track,
                "0000000000000000",
                &s.name,
                &s.artist,
            );
            let _ = toggle(AppleMusic, Track, &s.id, &s.name, &s.artist);
        }
        println!(
            "missing: {:?}",
            toggle(AppleMusic, Track, "0000000000000000", "no such song", "x")
        );
        println!(
            "states: {} / {}",
            state("com.spotify.client"),
            state("com.apple.Music")
        );
    }
}
