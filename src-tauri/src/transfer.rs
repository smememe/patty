use super::{
    Config, ExportedConfig, config, float, icons, memo, referenced_icon_ids, write_atomic,
};
use crate::i18n::t;
use crate::tf;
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

/// The one in use. What it leaves out is what it shows without it.
fn read_screen(dir: &Path) -> Result<Screen, String> {
    let mut lcd: Screen = read(dir, "lcd.json")?;
    lcd.settings = crate::lcd::filled(&lcd.settings);
    Ok(lcd)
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
                return Err(tf!("ディスプレイの {key} が正しくありません"; key = key));
            }
        }
        for key in ["half", "english", "week", "full"] {
            if !s[key].is_boolean() {
                return Err(tf!("ディスプレイの {key} が正しくありません"; key = key));
            }
        }
        let images = s["images"]
            .as_array()
            .ok_or(t("ディスプレイの画像がありません"))?;
        if images.len() > 5
            || s["image"]
                .as_u64()
                .is_none_or(|i| i >= images.len().max(1) as u64)
        {
            return Err(t("ディスプレイの画像の番号または枚数が正しくありません").into());
        }
        for url in images {
            let err = t("ディスプレイの画像が正しくありません");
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
    let opacity = float::OPACITY_MIN..=float::OPACITY_MAX;
    let ok = opacity.contains(&window.opacity)
        && window.opacities.values().all(|v| opacity.contains(v))
        && window.places.values().all(|p| p.width > 0.);
    ok.then_some(())
        .ok_or_else(|| t("チートシートのウィンドウの値が正しくありません").into())
}

fn check_memo(text: &str) -> Result<(), String> {
    (memo::clamp_text(text) == text)
        .then_some(())
        .ok_or_else(|| t("メモの値が正しくありません").into())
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
            lcd: read_screen(dir)?,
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
                "lcd.json" => read_screen(dir).and_then(|lcd| lcd.validate()),
                "float.json" => read::<float::Settings>(dir, name).and_then(|w| check_window(&w)),
                _ => read::<memo::Memo>(dir, name).and_then(|m| check_memo(&m.text)),
            };
            let Err(e) = alone else { continue };
            eprintln!("Patty: {name} を退避して続けます: {e}");
            let path = dir.join(name);
            fs::rename(&path, path.with_extension("json.broken.bak")).map_err(
                |e| tf!("読み込めなかったファイルのバックアップを作成できませんでした: {e}"; e = e),
            )?;
        }
        Self::capture(dir, config, preferences)
    }

    pub(super) fn validate_extra(&self) -> Result<(), String> {
        self.lcd.validate()?;
        if self
            .preferences
            .is_some_and(|p| !(0.0..=100.0).contains(&p.sound_volume))
        {
            return Err(t("音量の値が正しくありません").into());
        }
        check_window(&self.window)?;
        check_memo(&self.memo)?;
        if let Some(images) = &self.icon_images {
            if images.len() > icons::ICON_IMPORT_MAX_COUNT {
                return Err(t("アイコン画像の枚数が正しくありません").into());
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
        self.backup_at_home(dir, super::home_directory().as_deref())
    }

    fn backup_at_home(&self, dir: &Path, home: Option<&str>) -> Result<(), String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        let backup = config::backup_path(&dir.join("config.json"), now.as_secs() as i64);
        let folder = backup.parent().unwrap();
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let mut portable = self.clone();
        portable.config = super::home_path::portable(&self.config, home);
        portable.save(&backup)?;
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
            .ok_or(t("音量と確認の設定がありません"))?;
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
                        .map_err(|e| tf!("{name} のバックアップを作成できませんでした: {e}"; name = name, e = e))?;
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
                    error.push_str(&tf!(" 復元失敗: {e}"; e = e))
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

    #[test]
    fn a_screen_that_only_the_knob_has_set_can_be_exported() {
        let dir = std::env::temp_dir().join(format!("patty-knob-only-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let text = r#"{"settings":{"top":"profile","main":"clock","light":1,"lit":1},"seen":true}"#;
        fs::write(dir.join("lcd.json"), text).unwrap();
        let now = ExportedConfig::capture(&dir, Config::default(), None).unwrap();
        assert_eq!(now.lcd.settings["light"], 1);
        assert_eq!(
            now.lcd.settings["images"],
            serde_json::json!(["lcd-patty.png"])
        );
        fs::write(dir.join("lcd.json"), r#"{"settings":[],"seen":true}"#).unwrap();
        assert!(ExportedConfig::capture(&dir, Config::default(), None).is_err());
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
        // The presets of 1.2.0 that are not used any more go along.
        let label = |text: &str| config::Binding {
            label: Some(text.into()),
            ..Default::default()
        };
        for key in ["@left:fm1/btn.FX", "@top:smc-1/pad.1"] {
            cfg.profiles[0].bindings.insert(key.into(), label(key));
        }
        cfg.profiles[0].find_presets();
        let sets = cfg.profiles[0].action_sets.get_mut("fm1").unwrap();
        sets.names.insert("left".into(), t("カラー").into());
        let picked = [("smc-1".to_string(), config::Preset::Top)].into();
        cfg.sets_in_use
            .insert(config::COMMON_PROFILE.into(), picked);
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
        let (now, before) = (&actual.config, &export.config);
        assert_eq!(now.profiles[0].action_sets.len(), 2);
        assert_eq!(now.profiles, before.profiles);
        assert_eq!(now.sets_in_use, before.sets_in_use);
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
        // All but what was taken out since: whether a click puts the pointer back, and how many times a
        // notch of a knob runs its action.
        let drop_gone = |settings: &mut Value| {
            for control in ["smc-1/test.02", "smc-1/test.03"] {
                let click = &mut settings["profiles"][0]["bindings"][control]["press"];
                click.as_object_mut().unwrap().remove("restore").unwrap();
            }
            let bindings = settings["profiles"][0]["bindings"].as_object_mut().unwrap();
            let had = (bindings.values_mut())
                .filter_map(|b| b.as_object_mut()?.remove("repeat"))
                .count();
            assert_eq!(had, 2);
        };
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
        let mut settings = old(files[0].1);
        drop_gone(&mut settings);
        assert_eq!(serde_json::to_value(&config).unwrap(), settings);
        let window: float::Settings = read(&dir, "float.json").unwrap();
        let mut sheet = old(files[2].1);
        sheet["screen"] = json!(false);
        assert_eq!(serde_json::to_value(window).unwrap(), sheet);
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
        expected["window"]["screen"] = json!(false);
        drop_gone(&mut expected);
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

#[cfg(test)]
mod home_path_tests {
    use super::*;
    use crate::{
        config::{Action, Binding},
        home_path, parse_imported_config_with_home,
    };

    fn open(target: &str) -> Action {
        Action::Open {
            target: target.into(),
            folder: false,
        }
    }

    fn with_target(target: &str) -> Config {
        let mut config = Config::default();
        config.profiles[0].bindings.insert(
            "fm1/btn.FX".into(),
            Binding {
                press: Some(open(target)),
                ..Default::default()
            },
        );
        config
    }

    fn target(config: &Config) -> &Action {
        config.profiles[0].bindings["fm1/btn.FX"]
            .press
            .as_ref()
            .unwrap()
    }

    #[test]
    fn portable_export_paths() {
        for (home, original, expected) in [
            (
                "/Users/a",
                "/Users/a/Documents/x.clip",
                "~/Documents/x.clip",
            ),
            ("/Users/a", "/Users/a", "~"),
            ("/Users/a", "/Applications/x.app", "/Applications/x.app"),
            ("/Users/a", "/Users/ab/x", "/Users/ab/x"),
            (
                r"C:\Users\a",
                r"c:/USERS/A/Documents\x.clip",
                "~/Documents/x.clip",
            ),
            (r"C:\Users\a", r"c:\users\A", "~"),
            ("/Users/a", "/Users//a/x", "~/x"),
            ("/Users/a", "/Users/./a//x/", "~/x/"),
            ("/Users/a", "/Users/a/../b/x", "~/../b/x"),
            (r"C:\Users\a", r"C:\Users\\a\.\x", "~/x"),
            (r"\\nas\home\a", r"\\nas\home\\a\x", "~/x"),
            (r"C:\Users\a", r"C:\Users\ab\x", r"C:\Users\ab\x"),
            ("/Users/a", " /Users/a/x y.clip ", "~/x y.clip"),
            ("/Users/a", " /Users/a ", "~"),
            ("/Users/a", " /Applications/x.app ", " /Applications/x.app "),
            (r"C:\Users\a", " C:\\Users\\a\\x\t", "~/x"),
            (r"C:\Users\a", " D:/x ", " D:/x "),
        ] {
            let mut config = with_target(original);
            home_path::shorten(&mut config, Some(home)).unwrap();
            assert_eq!(target(&config), &open(expected));
        }
        assert!(home_path::shorten(&mut Config::default(), None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_home_folder_is_known_by_another_name() {
        // A link stands in for the other letter case, which not every disk opens.
        let dir = std::env::temp_dir().join(format!("patty-home-name-{}", std::process::id()));
        fs::create_dir_all(dir.join("絵描き")).unwrap();
        fs::create_dir_all(dir.join("other")).unwrap();
        std::os::unix::fs::symlink(dir.join("絵描き"), dir.join("same")).unwrap();
        let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
        for (original, expected) in [
            (path("same/a/1.clip"), "~/a/1.clip".to_owned()),
            (path("same"), "~".to_owned()),
            (path("other/a"), path("other/a")),
            (path("none/a"), path("none/a")),
        ] {
            let mut config = with_target(&original);
            home_path::shorten(&mut config, Some(&path("絵描き"))).unwrap();
            assert_eq!(target(&config), &open(&expected));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn portable_import_paths() {
        for (home, original, expected) in [
            (Some("/Users/b"), "~", "/Users/b"),
            (Some("/Users/b"), "~/x", "/Users/b/x"),
            (Some("/Users/b"), r"~\x", "/Users/b/x"),
            (Some(r"C:\Users\b"), "~/x", r"C:\Users\b\x"),
            (Some(r"C:\Users\b"), r"~\x", r"C:\Users\b\x"),
            (None, "/Users/a/x", "/Users/a/x"),
            (
                Some("/Users/b"),
                "~/書類/原稿/1.clip",
                "/Users/b/書類/原稿/1.clip",
            ),
            (
                Some("/Users/b"),
                r"~\書類\原稿\1.clip",
                "/Users/b/書類/原稿/1.clip",
            ),
            (Some("/Users/b"), r"~/a\b", r"/Users/b/a\b"),
            (
                Some(r"C:\Users\b"),
                "~/書類/原稿/1.clip",
                r"C:\Users\b\書類\原稿\1.clip",
            ),
        ] {
            let mut config = with_target(original);
            home_path::expand(&mut config, home).unwrap();
            assert_eq!(target(&config), &open(expected));
            config.validate().unwrap();
        }
        for invalid in ["~b/x", "relative/x"] {
            let mut config = with_target(invalid);
            home_path::expand(&mut config, Some("/Users/b")).unwrap();
            assert!(config.validate().is_err());
        }
        for portable in ["~", "~/x", r"~\x"] {
            assert!(home_path::expand(&mut with_target(portable), None).is_err());
        }
    }

    #[test]
    fn portable_paths_visit_all_bindings() {
        let mut config = with_target("/Users/a/x");
        let mut other = config.profiles[0].clone();
        other.id = "other".into();
        other.bindings.clear();
        for key in ["fm1@left:btn.FX", "fm1/knob.1:cw", "fm1/knob.1:ccw"] {
            other.bindings.insert(
                key.into(),
                Binding {
                    press: Some(open("/Users/a/x")),
                    ..Default::default()
                },
            );
        }
        config.profiles.push(other);
        // Also in what is still being set, and in what that was before.
        let draft = |home: &str| {
            serde_json::json!({ "type": "sequence", "steps": [
                { "type": "open", "target": format!("{home}/x") },
                { "type": "open", "folder": true, "target": "", "was": [{ "type": "open", "target": format!("{home}/y") }] },
                { "type": "text", "text": "/Users/a" },
            ] })
        };
        let drafted = Binding {
            press_draft: Some(draft("/Users/a")),
            long_press_draft: Some(draft("/Users/a")),
            ..Default::default()
        };
        (config.profiles[0].bindings).insert("fm1/btn.SEL".into(), drafted);
        let take_draft = |config: &mut Config, home: &str| {
            let binding = &config.profiles[0].bindings["fm1/btn.SEL"];
            assert_eq!(binding.press_draft, Some(draft(home)));
            assert_eq!(binding.long_press_draft, Some(draft(home)));
            config.profiles[0].bindings.remove("fm1/btn.SEL").unwrap()
        };
        home_path::shorten(&mut config, Some("/Users/a")).unwrap();
        let drafted = take_draft(&mut config, "~");
        for profile in &config.profiles {
            for binding in profile.bindings.values() {
                assert_eq!(binding.press, Some(open("~/x")));
            }
        }
        (config.profiles[0].bindings).insert("fm1/btn.SEL".into(), drafted);
        home_path::expand(&mut config, Some("/Users/b")).unwrap();
        take_draft(&mut config, "/Users/b");
        for profile in &config.profiles {
            for binding in profile.bindings.values() {
                assert_eq!(binding.press, Some(open("/Users/b/x")));
            }
        }
    }

    #[test]
    fn an_export_has_nothing_of_what_was_there_before() {
        let url = json!({ "type": "url", "url": "https://example.com/" });
        let text = json!({ "type": "text", "text": "B" });
        let folder = json!({ "type": "open", "folder": true, "target": "/d" });
        let unset = json!({ "type": "open", "folder": true, "target": "" });
        let with_was = |action: &Value| {
            let mut action = action.clone();
            action["was"] = json!([url]);
            action
        };
        let steps = |steps: &[&Value]| json!({ "type": "sequence", "steps": steps });
        let bindings = json!({
            // One that is set, one that is not, a macro that is set and one with a step that is not.
            "fm1/btn.FX": { "press": folder, "pressDraft": with_was(&folder) },
            "fm1/btn.SEL": { "longPressDraft": with_was(&unset) },
            "fm1/btn.ENV": { "press": steps(&[&folder]), "pressDraft": steps(&[&with_was(&folder)]) },
            "fm1/btn.REC": { "press": steps(&[&text]), "pressDraft": steps(&[&with_was(&unset), &text]) },
        });
        let mut config = Config::default();
        config.profiles[0].bindings = serde_json::from_value(bindings).unwrap();
        config.validate().unwrap();
        home_path::leave_out_former(&mut config);
        assert_eq!(
            serde_json::to_value(&config.profiles[0].bindings).unwrap(),
            json!({
                "fm1/btn.FX": { "press": folder },
                "fm1/btn.ENV": { "press": steps(&[&folder]) },
                "fm1/btn.REC": { "press": steps(&[&text]), "pressDraft": steps(&[&unset, &text]) },
            })
        );
    }

    #[test]
    fn portable_json_round_trip_and_backup() {
        let dir = std::env::temp_dir().join(format!("patty-home-path-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut config = with_target("/Users/a/x");
        let binding = config.profiles[0].bindings.get_mut("fm1/btn.FX").unwrap();
        binding.long_press = Some(Action::Sequence {
            steps: vec![
                open("/Users/a/y"),
                Action::Text {
                    text: "/Users/a".into(),
                },
            ],
        });
        binding.label = Some("/Users/a".into());
        config.wip_account_name = "/Users/a".into();
        let backup = ExportedConfig::capture(&dir, config.clone(), None).unwrap();
        let file = config::backup_dir(&dir.join("config.json"));
        let back = |saved_at: Option<&str>, read_at: Option<&str>| {
            fs::remove_dir_all(&file).ok();
            backup.backup_at_home(&dir, saved_at).unwrap();
            let path = fs::read_dir(&file).unwrap().next().unwrap().unwrap().path();
            let json = fs::read_to_string(path).unwrap();
            assert_eq!(json.contains("/Users/a/x"), saved_at.is_none());
            let next = parse_imported_config_with_home(&json, "backup", read_at).unwrap();
            target(&next.config).clone()
        };
        assert_eq!(back(Some("/Users/a"), Some("/Users/a")), open("/Users/a/x"));
        assert_eq!(back(Some("/Users/a"), Some("/Users/b")), open("/Users/b/x"));
        assert_eq!(back(None, None), open("/Users/a/x"));
        let mut export = backup.clone();
        home_path::shorten(&mut export.config, Some("/Users/a")).unwrap();
        let json = serde_json::to_string(&export).unwrap();
        assert!(!json.contains("/Users/a/x"));
        assert!(!json.contains("/Users/a/y"));
        let next = parse_imported_config_with_home(&json, "export", Some("/Users/b")).unwrap();
        assert_eq!(target(&next.config), &open("/Users/b/x"));
        let binding = &next.config.profiles[0].bindings["fm1/btn.FX"];
        assert_eq!(
            binding.long_press,
            Some(Action::Sequence {
                steps: vec![
                    open("/Users/b/y"),
                    Action::Text {
                        text: "/Users/a".into()
                    }
                ]
            })
        );
        assert_eq!(binding.label.as_deref(), Some("/Users/a"));
        assert_eq!(next.config.wip_account_name, "/Users/a");
        assert!(parse_imported_config_with_home(&json, "export", None).is_err());
        let long_home = format!("/{}", "a".repeat(config::OPEN_MAX));
        assert!(parse_imported_config_with_home(&json, "export", Some(&long_home)).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
