use super::{
    Config, ExportedConfig, config, float, icons, memo, referenced_icon_ids, write_atomic,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct Preferences {
    pub sound_volume: f64,
    pub confirm_clear: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Screen {
    settings: Value,
    seen: bool,
    #[serde(default, deserialize_with = "crate::lcd::led::Mode::read")]
    led: crate::lcd::led::Mode,
}

fn read<T: Default + serde::de::DeserializeOwned>(dir: &Path, name: &str) -> Result<T, String> {
    let path = dir.join(name);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

impl Screen {
    fn validate(&self) -> Result<(), String> {
        let s = &self.settings;
        crate::lcd::check_size(s)?;
        if s.is_null() {
            return Ok(());
        }
        for (key, choices) in [
            ("face", json!([0, 1, 2])),
            ("top", json!(["profile", "date", "song", null])),
            (
                "main",
                json!(["clock", "calendar", "picture", "jacket", null]),
            ),
            ("foot", json!(["clock", "song", null])),
            ("start", json!([0, 1])),
            ("light", json!([0, 1, 2, "off"])),
            ("lit", json!([0, 1, 2])),
        ] {
            if !s
                .get(key)
                .is_some_and(|v| choices.as_array().unwrap().contains(v))
            {
                return Err(format!("液晶の {key} が不正です"));
            }
        }
        for key in ["half", "english", "week", "full"] {
            if !s[key].is_boolean() {
                return Err(format!("液晶の {key} が不正です"));
            }
        }
        let images = s["images"].as_array().ok_or("液晶画像がありません")?;
        if images.len() > 5
            || s["image"]
                .as_u64()
                .is_none_or(|i| i >= images.len().max(1) as u64)
        {
            return Err("液晶画像の番号または枚数が不正です".into());
        }
        for url in images {
            let err = "液晶画像が不正です";
            let url = url.as_str().ok_or(err)?;
            if url == "lcd-patty.png" {
                continue;
            }
            let (prefix, data) = url.split_once(',').ok_or(err)?;
            let fmt = match prefix {
                "data:image/png;base64" => image::ImageFormat::Png,
                "data:image/jpeg;base64" => image::ImageFormat::Jpeg,
                _ => return Err(err.into()),
            };
            if data.len() > 400_000 {
                return Err(err.into());
            }
            let bytes = icons::base64_decode(data)?;
            let image = icons::decode_picked_image(&bytes)?;
            if image::guess_format(&bytes).ok() != Some(fmt)
                || (image.width(), image.height()) != (240, 240)
            {
                return Err(err.into());
            }
        }
        Ok(())
    }
}

fn check_window(window: &float::Settings) -> Result<(), String> {
    let ok = (float::OPACITY_MIN..=float::OPACITY_MAX).contains(&window.opacity)
        && window.places.values().all(|p| p.width > 0.);
    ok.then_some(())
        .ok_or_else(|| "チートシートの窓の値が不正です".into())
}

fn check_memo(text: &str) -> Result<(), String> {
    (memo::clamp_text(text) == text)
        .then_some(())
        .ok_or_else(|| "メモの値が不正です".into())
}

impl ExportedConfig {
    pub(super) fn capture(
        dir: &Path,
        config: Config,
        preferences: Option<Preferences>,
    ) -> Result<Self, String> {
        let out = Self {
            config,
            preferences,
            icon_images: None,
            lcd: read(dir, "lcd.json")?,
            window: read(dir, "float.json")?,
            memo: read::<memo::Memo>(dir, "memo.json")?.text,
        };
        out.validate_extra()?;
        Ok(out)
    }

    /// What there is now, for the backup before other settings take its place. A file that cannot be read must not
    /// keep the user from going back to a backup: it is kept beside, and the defaults stand for it.
    pub(super) fn capture_or_default(
        dir: &Path,
        config: Config,
        preferences: Option<Preferences>,
    ) -> Result<Self, String> {
        for name in ["lcd.json", "float.json", "memo.json"] {
            let alone = match name {
                "lcd.json" => read::<Screen>(dir, name).and_then(|lcd| lcd.validate()),
                "float.json" => read::<float::Settings>(dir, name).and_then(|w| check_window(&w)),
                _ => read::<memo::Memo>(dir, name).and_then(|m| check_memo(&m.text)),
            };
            let Err(e) = alone else { continue };
            eprintln!("Patty: {name} を退避して続けます: {e}");
            let path = dir.join(name);
            fs::rename(&path, path.with_extension("json.broken.bak"))
                .map_err(|e| format!("{name} を退避できませんでした: {e}"))?;
        }
        Self::capture(dir, config, preferences)
    }

    pub(super) fn validate_extra(&self) -> Result<(), String> {
        self.lcd.validate()?;
        if self
            .preferences
            .is_some_and(|p| !(0.0..=100.0).contains(&p.sound_volume))
        {
            return Err("音量の値が不正です".into());
        }
        check_window(&self.window)?;
        check_memo(&self.memo)?;
        if let Some(images) = &self.icon_images {
            if images.len() > icons::ICON_IMPORT_MAX_COUNT {
                return Err("アイコン画像の枚数が不正です".into());
            }
            for (id, data) in images {
                icons::validate_imported_icon_png(id, data)?;
            }
        }
        Ok(())
    }

    pub(super) fn bundle_icons(&mut self, dir: &Path) -> Result<usize, String> {
        let (images, missing) = icons::collect_export_icons(
            &dir.join("icons"),
            referenced_icon_ids(&self.config.profiles),
        );
        self.icon_images = Some(images);
        self.validate_extra()?;
        Ok(missing.len())
    }

    pub(super) fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(path, &bytes)
    }

    pub(super) fn backup(&self, dir: &Path) -> Result<(), String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        let backup = config::backup_path(&dir.join("config.json"), now.as_secs() as i64);
        let folder = backup.parent().unwrap();
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        self.save(&backup)?;
        if let Err(e) = config::prune_backups(folder, &backup) {
            eprintln!("Patty: {e}");
        }
        Ok(())
    }

    pub(super) fn restore(
        mut self,
        dir: &Path,
        current: &Self,
        keep_current: bool,
        commit: impl FnOnce(Config) -> Result<(), String>,
    ) -> Result<Preferences, String> {
        let preferences = self
            .preferences
            .or(current.preferences)
            .ok_or("音量と確認の設定がありません")?;
        let icons_dir = dir.join("icons");
        // An image found neither in the file nor in this computer's icons is dropped from its control,
        // so a file written while an image was missing still reads; the rest of the control stays.
        let found = |id: &str| match &self.icon_images {
            Some(images) if images.contains_key(id) => true,
            _ => icons::is_valid_icon_image_id(id) && icons_dir.join(format!("{id}.png")).is_file(),
        };
        let missing: Vec<String> = referenced_icon_ids(&self.config.profiles)
            .into_iter()
            .filter(|id| !found(id))
            .map(str::to_owned)
            .collect();
        if !missing.is_empty() {
            for profile in &mut self.config.profiles {
                for binding in profile.bindings.values_mut() {
                    for slot in [&mut binding.icon_image, &mut binding.long_icon_image] {
                        if slot.as_ref().is_some_and(|id| missing.contains(id)) {
                            *slot = None;
                        }
                    }
                }
                profile.bindings.retain(|_, b| !b.is_empty());
            }
            eprintln!(
                "Patty: 見つからないアイコン画像{}件を外して読み込みます",
                missing.len()
            );
        }
        // Nothing of the user's: a backup of it would push out one that is.
        if keep_current {
            current.backup(dir)?;
        } else {
            // The files beside the settings may still be the user's: a copy of each, apart from the backups.
            for name in ["lcd.json", "float.json", "memo.json"] {
                let path = dir.join(name);
                if path.is_file() {
                    fs::copy(&path, path.with_extension("json.before-import.bak"))
                        .map_err(|e| format!("{name} の控えを残せませんでした: {e}"))?;
                }
            }
        }
        if let Some(images) = &self.icon_images {
            icons::import_bundled_icons(&icons_dir, images)?;
        }
        let mut memo = read::<memo::Memo>(dir, "memo.json")?;
        memo.text = self.memo;
        let files = [
            ("lcd.json", serde_json::to_vec(&self.lcd)),
            ("float.json", serde_json::to_vec(&self.window)),
            ("memo.json", serde_json::to_vec(&memo)),
        ];
        let mut undo = Vec::new();
        let result = (|| {
            for (name, data) in files {
                let path = dir.join(name);
                let old = match fs::read(&path) {
                    Ok(bytes) => Some(bytes),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(e.to_string()),
                };
                write_atomic(&path, &data.map_err(|e| e.to_string())?)?;
                undo.push((path, old));
            }
            commit(self.config)
        })();
        if let Err(mut error) = result {
            for (path, old) in undo {
                let restored = match old {
                    Some(bytes) => write_atomic(&path, &bytes),
                    None => fs::remove_file(&path).map_err(|e| e.to_string()),
                };
                if let Err(e) = restored {
                    error.push_str(&format!(" 復元失敗: {e}"))
                }
            }
            return Err(error);
        }
        Ok(preferences)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_imported_config;

    #[test]
    fn unreadable_files_do_not_block_going_back_to_a_backup() {
        let dir = std::env::temp_dir().join(format!("patty-broken-now-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lcd.json"), "{ broken").unwrap();
        fs::write(dir.join("float.json"), r#"{"opacity":9}"#).unwrap();
        fs::write(dir.join("memo.json"), "").unwrap();
        assert!(ExportedConfig::capture(&dir, Config::default(), None).is_err());
        let now = ExportedConfig::capture_or_default(&dir, Config::default(), None).unwrap();
        assert_eq!(now.memo, "");
        assert_eq!(
            fs::read_to_string(dir.join("lcd.json.broken.bak")).unwrap(),
            "{ broken"
        );
        assert!(!dir.join("memo.json").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    fn setup(name: &str) -> (std::path::PathBuf, ExportedConfig) {
        let dir = std::env::temp_dir().join(format!("patty-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let current = ExportedConfig::capture(
            &dir,
            Config::default(),
            Some(Preferences {
                sound_volume: 50.,
                confirm_clear: true,
            }),
        )
        .unwrap();
        (dir, current)
    }

    #[test]
    fn all_settings_round_trip_and_backup() {
        let (dir, current) = setup("transfer");
        let src = dir.join("source");
        fs::create_dir_all(&src).unwrap();
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(240, 240)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let url = format!(
            "data:image/png;base64,{}",
            icons::base64_encode(bytes.get_ref())
        );
        let (id, png) = icons::normalize_icon_png(bytes.get_ref()).unwrap();
        icons::save_icon_png(&src.join("icons"), &id, &png).unwrap();
        let mut cfg = Config {
            long_press_ms: 450,
            ..Config::default()
        };
        cfg.devices[0].name = "移行".into();
        cfg.profiles[0].bindings.insert(
            "fm1/btn.FX".into(),
            config::Binding {
                icon_image: Some(id),
                ..Default::default()
            },
        );
        let preferences = Preferences {
            sound_volume: 23.,
            confirm_clear: false,
        };
        let lcd = json!({"settings":{"face":1,"top":"date","main":"picture","foot":null,"start":1,"half":false,"english":true,"week":false,"full":true,"light":2,"lit":2,"images":[url],"image":0},"seen":true,"led":"bright"});
        fs::write(src.join("lcd.json"), lcd.to_string()).unwrap();
        fs::write(src.join("float.json"),json!({"on":true,"front":false,"buttons":true,"opacity":64,"devices":["fm1"],"places":{"fm1":{"x":-10.0,"top":40.0,"width":360.0}}}).to_string()).unwrap();
        fs::write(
            src.join("memo.json"),
            json!({"text":"メモ","size":30.0}).to_string(),
        )
        .unwrap();
        let mut export = ExportedConfig::capture(&src, cfg, Some(preferences)).unwrap();
        export.bundle_icons(&src).unwrap();
        let file = dir.join("export.json");
        export.save(&file).unwrap();
        let next = parse_imported_config(&fs::read_to_string(file).unwrap(), "export").unwrap();
        let path = dir.join("config.json");
        config::save(&path, &current.config).unwrap();
        for key in ["lcd", "iconImages"] {
            let mut broken = serde_json::to_value(&export).unwrap();
            if key == "lcd" {
                broken[key]["settings"]["images"][0] = json!("data:image/png;base64,AAAA");
            } else {
                *broken[key]
                    .as_object_mut()
                    .unwrap()
                    .values_mut()
                    .next()
                    .unwrap() = json!("AAAA");
            }
            assert!(
                parse_imported_config(&broken.to_string(), "broken")
                    .and_then(
                        |bad| bad.restore(&dir, &current, true, |cfg| config::save(&path, &cfg))
                    )
                    .is_err()
            );
            assert_eq!(config::load(&path).unwrap(), current.config);
            for name in ["lcd.json", "float.json", "memo.json", "backups", "icons"] {
                assert!(!dir.join(name).exists());
            }
        }
        let restored = next
            .restore(&dir, &current, true, |cfg| config::save(&path, &cfg))
            .unwrap();
        assert_eq!(restored, preferences);
        let mut actual =
            ExportedConfig::capture(&dir, config::load(&path).unwrap(), Some(restored)).unwrap();
        actual.bundle_icons(&dir).unwrap();
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(export).unwrap()
        );
        let backup = fs::read_dir(config::backup_dir(&path))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let saved = parse_imported_config(&fs::read_to_string(backup).unwrap(), "backup").unwrap();
        assert_eq!(
            serde_json::to_value(saved).unwrap(),
            serde_json::to_value(current).unwrap()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    /// The files in `testdata/settings-1.0.0` were written by the code of 1.0.0, with every kind of action
    /// in them. Never write them anew: users have files like these.
    #[test]
    fn settings_of_1_0_0_are_read_whole() {
        let old = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let (dir, current) = setup("from-1.0.0");
        let files = [
            (
                "config.json",
                include_str!("../testdata/settings-1.0.0/config.json"),
            ),
            (
                "lcd.json",
                include_str!("../testdata/settings-1.0.0/lcd.json"),
            ),
            (
                "float.json",
                include_str!("../testdata/settings-1.0.0/float.json"),
            ),
            (
                "memo.json",
                include_str!("../testdata/settings-1.0.0/memo.json"),
            ),
        ];
        for (name, text) in files {
            fs::write(dir.join(name), text).unwrap();
        }
        // Updated in place: all that was in the files is there.
        let config = config::load(&dir.join("config.json")).unwrap();
        assert_eq!(serde_json::to_value(&config).unwrap(), old(files[0].1));
        let window: float::Settings = read(&dir, "float.json").unwrap();
        assert_eq!(serde_json::to_value(window).unwrap(), old(files[2].1));
        let memo: memo::Memo = read(&dir, "memo.json").unwrap();
        assert_eq!(serde_json::to_value(memo).unwrap(), old(files[3].1));
        let kept = ExportedConfig::capture(&dir, config, None).unwrap();
        let mut screen = old(files[1].1);
        screen["led"] = json!("off");
        assert_eq!(serde_json::to_value(&kept.lcd).unwrap(), screen);

        // A file that was exported, read into settings that are something else.
        let export = include_str!("../testdata/settings-1.0.0/export.json");
        let next = parse_imported_config(export, "1.0.0").unwrap();
        let path = dir.join("config.json");
        let preferences = next
            .restore(&dir, &current, true, |cfg| config::save(&path, &cfg))
            .unwrap();
        let mut now =
            ExportedConfig::capture(&dir, config::load(&path).unwrap(), Some(preferences)).unwrap();
        now.bundle_icons(&dir).unwrap();
        let mut expected = old(export);
        expected["lcd"]["led"] = json!("off");
        assert_eq!(serde_json::to_value(now).unwrap(), expected);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_good_memo_is_kept_when_the_settings_were_unreadable() {
        let (dir, current) = setup("memo-kept");
        let mine = json!({"text":"消えては困る","size":30.0}).to_string();
        fs::write(dir.join("memo.json"), &mine).unwrap();
        let next =
            parse_imported_config(&serde_json::to_string(&current).unwrap(), "backup").unwrap();
        next.restore(&dir, &current, false, |_| Ok(())).unwrap();
        assert_eq!(read::<memo::Memo>(&dir, "memo.json").unwrap().text, "");
        assert_eq!(
            fs::read_to_string(dir.join("memo.json.before-import.bak")).unwrap(),
            mine
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn backup_uses_local_icons_and_preserves_preferences() {
        let (dir, mut current) = setup("local-icons");
        let id = icons::icon_id_for_png(b"missing");
        current.config.profiles[0].bindings.insert(
            "fm1/btn.FX".into(),
            config::Binding {
                icon_image: Some(id.clone()),
                ..Default::default()
            },
        );
        current.preferences = Some(Preferences {
            sound_volume: 17.,
            confirm_clear: false,
        });
        let mut backup = serde_json::to_value(&current).unwrap();
        assert!(backup.get("iconImages").is_none());
        backup["preferences"]["soundVolume"] = json!(17);
        parse_imported_config(&backup.to_string(), "integer").unwrap();
        backup.as_object_mut().unwrap().remove("preferences");
        let next = parse_imported_config(&backup.to_string(), "backup").unwrap();
        // Missing everywhere: the image is dropped and the rest reads.
        let mut committed = None;
        next.clone()
            .restore(&dir, &current, true, |cfg| {
                committed = Some(cfg);
                Ok(())
            })
            .unwrap();
        assert!(
            !committed.unwrap().profiles[0]
                .bindings
                .contains_key("fm1/btn.FX")
        );
        fs::remove_dir_all(dir.join("backups")).unwrap();
        let mut export = current.clone();
        assert_eq!(export.bundle_icons(&dir).unwrap(), 1);
        export.save(&dir.join("export.json")).unwrap();
        assert!(export.icon_images.unwrap().is_empty());
        fs::create_dir_all(dir.join("icons")).unwrap();
        fs::write(dir.join(format!("icons/{id}.png")), b"missing").unwrap();
        assert_eq!(
            next.restore(&dir, &current, true, |_| Ok(())).unwrap(),
            current.preferences.unwrap()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_files_never_reach_restore() {
        let (dir, current) = setup("invalid-transfer");
        let mut original = serde_json::to_value(&current).unwrap();
        original["iconImages"] = json!({});
        for pointer in [
            "/window/buttons",
            "/preferences/confirmClear",
            "/memo",
            "/longPressMs",
            "/lcd/seen",
            "/iconImages",
        ] {
            let mut bad = original.clone();
            *bad.pointer_mut(pointer).unwrap() = Value::Null;
            assert!(
                parse_imported_config(&bad.to_string(), "invalid")
                    .and_then(|next| next.restore(&dir, &current, true, |_| panic!("committed")))
                    .is_err()
            );
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn defaults_standing_for_a_broken_file_push_out_no_backup() {
        let dir = std::env::temp_dir().join(format!("patty-broken-restore-{}", std::process::id()));
        fs::create_dir_all(dir.join("backups")).unwrap();
        let read = |keep| {
            let current = ExportedConfig::capture(
                &dir,
                Config::default(),
                Some(Preferences {
                    sound_volume: 50.0,
                    confirm_clear: true,
                }),
            )
            .unwrap();
            let next = ExportedConfig::capture(&dir, Config::default(), None).unwrap();
            next.restore(&dir, &current, keep, |_| Ok(())).unwrap();
            fs::read_dir(dir.join("backups")).unwrap().count()
        };
        assert_eq!(read(false), 0);
        assert_eq!(read(true), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
