//! Each picture and its hit map are replaced together.
use crate::float::{Area, Device, Hit};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
type Key = (String, String);
#[derive(Clone, Serialize, Deserialize)]
pub struct Image {
    #[serde(skip)]
    pub generation: u64,
    #[serde(skip)]
    pub png: Vec<u8>,
    pub hits: Vec<Hit>,
    /// `None` for a device without a screen, and in a picture of an earlier version.
    #[serde(default)]
    pub screen: Option<Area>,
    /// The device in the preset whose actions are in it: `@left:fm1`. `None` in a picture of an earlier version.
    #[serde(default)]
    pub drawn_as: Option<String>,
}
/// FNV-1a over the device and the profile: the same name in every version of Rust and of the app.
fn path(dir: &Path, key: &Key) -> PathBuf {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.0.bytes().chain([0]).chain(key.1.bytes()) {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    dir.join(format!("{h:016x}.sheet"))
}
#[test]
fn stable_names() {
    let key = ("fm1".to_string(), "p".to_string());
    assert_eq!(
        path(Path::new(""), &key),
        PathBuf::from("d540cc9fb21d4aff.sheet")
    );
}
fn report(path: &Path, e: impl std::fmt::Display) {
    crate::diag_log(&format!("float-cache {}: {e}", path.display()));
}
fn write(file: &Path, value: impl Serialize) {
    let result = serde_json::to_vec(&value)
        .map_err(|e| e.to_string())
        .and_then(|bytes| crate::write_atomic(file, &bytes));
    if let Err(e) = result {
        report(file, e);
    }
}
fn remove(file: &Path) {
    if let Err(e) = fs::remove_file(file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        report(file, e);
    }
}
fn png(file: &Path, alternate: bool) -> PathBuf {
    file.with_extension(if alternate { "alt.png" } else { "png" })
}
fn save_pair(file: &Path, key: &Key, image: &Image) -> Result<(), String> {
    // The float lock serializes saves. Only replacing the JSON publishes a new pair.
    let alternate = match fs::read(file) {
        Ok(data) => {
            let old: Result<(Key, bool, Image), _> = serde_json::from_slice(&data);
            old.is_ok_and(|(_, slot, _)| !slot)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.to_string()),
    };
    let data = serde_json::to_vec(&(key, alternate, image)).map_err(|e| e.to_string())?;
    let next = png(file, alternate);
    crate::write_atomic(&next, &image.png)?;
    if let Err(e) = crate::write_atomic(file, &data) {
        remove(&next);
        return Err(e);
    }
    remove(&png(file, !alternate));
    Ok(())
}
pub fn save(dir: &Path, key: &Key, image: &Image) {
    let file = path(dir, key).with_extension("json");
    if let Err(e) = save_pair(&file, key, image) {
        report(&file, e);
    }
}
/// `profiles`: the ids.
pub fn sync(dir: &Path, images: &mut HashMap<Key, Image>, devices: &[Device], profiles: &[String]) {
    write(&dir.join("devices.json"), (devices, profiles));
    images.retain(|key, _| {
        if devices.iter().any(|d| d.id == key.0) && profiles.contains(&key.1) {
            return true;
        }
        let file = path(dir, key);
        remove(&file.with_extension("json"));
        remove(&png(&file, false));
        remove(&png(&file, true));
        false
    });
}
fn read(file: &Path) -> Result<(Key, Image), String> {
    let (key, alternate, mut img): (Key, bool, Image) =
        serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    img.png = fs::read(png(file, alternate)).map_err(|e| e.to_string())?;
    image::load_from_memory_with_format(&img.png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((key, img))
}
/// After another settings file was read: its actions are not the ones in the pictures.
pub fn clear(dir: &Path) {
    let (_, mut images) = load(dir);
    sync(dir, &mut images, &[], &[]);
}
pub fn load(dir: &Path) -> (Vec<Device>, HashMap<Key, Image>) {
    let mut images = HashMap::new();
    if let Err(e) = fs::create_dir_all(dir) {
        report(dir, e);
        return (vec![], images);
    }
    let index = dir.join("devices.json");
    let (devices, profiles): (Vec<Device>, Vec<String>) = match fs::read(&index) {
        Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|e| {
            report(&index, e);
            Default::default()
        }),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                report(&index, e);
            }
            Default::default()
        }
    };
    for d in &devices {
        for p in &profiles {
            let sheet = p.strip_prefix(&format!("{}/", d.id)).unwrap_or(p);
            let key = (d.id.clone(), sheet.to_string());
            let legacy = path(dir, &key);
            remove(&legacy);
            let file = legacy.with_extension("json");
            if !matches!(file.try_exists(), Ok(false)) {
                match read(&file) {
                    Ok((k, mut img)) if k == key => {
                        img.generation = images.len() as u64 + 1;
                        images.insert(key, img);
                    }
                    Ok(_) => report(&file, "wrong device or profile"),
                    Err(e) => report(&file, e),
                }
            }
        }
    }
    (devices, images)
}
#[test]
fn nothing_is_left_after_a_clear() {
    let dir = std::env::temp_dir().join(format!("patty-cache-clear-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let key = ("a".to_string(), "p".to_string());
    let devices = [Device {
        id: key.0.clone(),
        name: "test".into(),
    }];
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let image = Image {
        generation: 1,
        png,
        hits: vec![],
        screen: None,
        drawn_as: None,
    };
    save(&dir, &key, &image);
    sync(
        &dir,
        &mut HashMap::from([(key.clone(), image)]),
        &devices,
        std::slice::from_ref(&key.1),
    );
    assert_eq!(load(&dir).1.len(), 1);
    clear(&dir);
    let (devices, images) = load(&dir);
    assert!(devices.is_empty() && images.is_empty());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "only the index");
    fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn round_trip() {
    let dir = std::env::temp_dir().join(format!("patty-cache-{}", std::process::id()));
    let (_, mut images) = load(&dir);
    let key = ("a/b".to_string(), "p".to_string());
    let devices = [Device {
        id: key.0.clone(),
        name: "test".into(),
    }];
    sync(&dir, &mut images, &devices, std::slice::from_ref(&key.1));
    let mut img = Image {
        generation: 1,
        png: include_bytes!("../icons/32x32.png").to_vec(),
        hits: vec![Hit {
            key: "k".into(),
            x: 0.,
            y: 0.,
            w: 1.,
            h: 1.,
            r: 0.,
            half: Some(crate::float::Half::Bottom),
            light: true,
            over_knob: false,
        }],
        screen: Some(Area {
            x: 0.25,
            y: 0.25,
            w: 0.5,
            h: 0.5,
        }),
        drawn_as: None,
    };
    save(&dir, &key, &img);
    let (_, mut images) = load(&dir);
    assert_eq!(images[&key].hits, img.hits);
    assert_eq!(images[&key].screen, img.screen);
    let file = path(&dir, &key).with_extension("json");
    assert_eq!(fs::read(png(&file, false)).unwrap(), img.png);
    assert!(fs::metadata(&file).unwrap().len() < img.png.len() as u64);
    // Interrupted before publishing the new JSON.
    fs::write(png(&file, true), b"incomplete").unwrap();
    assert_eq!(load(&dir).1[&key].png, img.png);
    img.drawn_as = Some("@left:a/b".into());
    save(&dir, &key, &img);
    assert_eq!(load(&dir).1[&key].drawn_as, img.drawn_as);
    assert!(!png(&file, false).exists());
    img.png.clear();
    save(&dir, &key, &img);
    assert!(load(&dir).1.is_empty());
    sync(&dir, &mut images, &devices, &[]);
    assert!(!path(&dir, &key).exists());
    fs::remove_file(dir.join("devices.json")).unwrap();
    fs::remove_dir(dir).unwrap();
}
