//! The words of the app outside its pages. The Japanese text in the code is the key, and `src/locales/<language>.json`
//! has the translations: the same file the pages read (`src/js/i18n.js`), handed to them by `page_script`. A text
//! without a translation stays Japanese.

use std::collections::HashMap;
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::OnceLock;

const ENGLISH: &str = include_str!("../../src/locales/en.json");
/// Marks every text that goes through here, to find the ones that do not.
const PSEUDO: &str = "qps";

struct Pack {
    lang: &'static str,
    texts: HashMap<String, String>,
}

/// What Settings offers. The names are in `src/js/language.js`.
const LANGUAGES: [&str; 2] = ["ja", "en"];
/// Where the choice is kept: next to the settings but not in them, since a backup of those can go to another computer.
static CHOICE: OnceLock<PathBuf> = OnceLock::new();

/// Before the first text is asked for: the language stays the same until Patty starts again.
pub fn init(identifier: &str) {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    match base {
        Some(base) => {
            let _ = CHOICE.set(base.join(identifier).join("language"));
        }
        None => eprintln!("Patty: no folder to keep the language in"),
    }
}

/// The language in use: the one chosen in Settings, else the one of the computer. `PATTY_LANG` goes before both, to
/// look at a translation. Japanese without `init`, as in the tests.
pub fn current() -> &'static str {
    static CURRENT: OnceLock<String> = OnceLock::new();
    CURRENT.get_or_init(|| {
        if let Ok(lang) = std::env::var("PATTY_LANG") {
            return lang;
        }
        let Some(file) = CHOICE.get() else {
            return "ja".into();
        };
        let chosen = match std::fs::read_to_string(file) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                eprintln!("Patty: could not read the language: {e}");
                None
            }
        };
        pick(chosen.as_deref(), system()).into()
    })
}

/// A choice this Patty does not know, such as one of a newer version, counts as none.
fn pick(chosen: Option<&str>, system: &'static str) -> &'static str {
    chosen
        .and_then(|c| LANGUAGES.into_iter().find(|l| *l == c.trim()))
        .unwrap_or(system)
}

/// Used from the next start on.
pub fn choose(lang: &str) -> Result<(), String> {
    if !LANGUAGES.contains(&lang) {
        return Err(format!("unknown language: {lang}"));
    }
    let file = CHOICE.get().ok_or("no folder to keep the language in")?;
    crate::write_atomic(file, lang.as_bytes())
}

/// The language of the computer where Patty has it, else English.
pub fn system() -> &'static str {
    offered(&system_tag())
}

/// `ja-JP` and `ja` are Japanese.
fn offered(tag: &str) -> &'static str {
    let first = tag.split(['-', '_']).next().unwrap_or_default();
    LANGUAGES
        .into_iter()
        .find(|l| l.eq_ignore_ascii_case(first))
        .unwrap_or("en")
}

#[cfg(target_os = "macos")]
fn system_tag() -> String {
    objc2_foundation::NSLocale::preferredLanguages()
        .firstObject()
        .map(|tag| tag.to_string())
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn system_tag() -> String {
    // The language the windows of Windows are in, not the one of dates and numbers. Its low ten bits are the language.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    if id & 0x3ff == 0x11 { "ja" } else { "en" }.into()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn system_tag() -> String {
    String::new()
}

/// None for Japanese.
fn pack() -> Option<&'static Pack> {
    static PACK: OnceLock<Option<Pack>> = OnceLock::new();
    PACK.get_or_init(|| pack_for(current())).as_ref()
}

fn pack_for(lang: &str) -> Option<Pack> {
    match lang {
        "en" => match serde_json::from_str(ENGLISH) {
            Ok(texts) => Some(Pack { lang: "en", texts }),
            Err(e) => {
                eprintln!("Patty: the English texts cannot be read: {e}");
                None
            }
        },
        PSEUDO => Some(Pack {
            lang: PSEUDO,
            texts: HashMap::new(),
        }),
        _ => None,
    }
}

impl Pack {
    fn look_up(&self, key: &str) -> String {
        if self.lang == PSEUDO {
            return format!("⟦{key}⟧");
        }
        match self.texts.get(key) {
            Some(text) if !text.is_empty() => text.clone(),
            _ => key.to_string(),
        }
    }
}

pub fn is_japanese() -> bool {
    pack().is_none()
}

/// A text without values, in the language of the app.
pub fn t(key: &'static str) -> &'static str {
    static SEEN: OnceLock<std::sync::Mutex<HashMap<&'static str, &'static str>>> = OnceLock::new();
    let Some(pack) = pack() else { return key };
    let mut seen = SEEN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    // Each text is kept once, for as long as the app runs.
    seen.entry(key)
        .or_insert_with(|| Box::leak(pack.look_up(key).into_boxed_str()))
}

/// The text of `key` with its values: see `tf!`.
pub fn filled(
    key: &'static str,
    listed: &[&dyn Display],
    named: &[(&str, &dyn Display)],
) -> String {
    fill(t(key), listed, named)
}

/// `{}` are the listed values in turn, `{0}` the first one wherever it stands, and `{name}` a named one.
fn fill(text: &str, listed: &[&dyn Display], named: &[(&str, &dyn Display)]) -> String {
    let (mut out, mut rest, mut turn) = (String::new(), text, 0);
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(close) = rest.find('}') else { break };
        let name = &rest[1..close];
        let value = if name.is_empty() {
            turn += 1;
            listed.get(turn - 1)
        } else if let Ok(i) = name.parse::<usize>() {
            listed.get(i)
        } else {
            named.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
        };
        match value {
            Some(value) => out.push_str(&value.to_string()),
            None => out.push_str(&rest[..=close]),
        }
        rest = &rest[close + 1..];
    }
    out + rest
}

/// `format!` in the language of the app. Values in the text are given by name after a `;`:
/// `tf!("開けませんでした ({}): {e}", path.display(); e = e)`.
#[macro_export]
macro_rules! tf {
    ($key:literal $(, $value:expr)* $(; $($name:ident = $named:expr),+)? $(,)?) => {
        if $crate::i18n::is_japanese() {
            format!($key $(, $value)* $($(, $name = $named)+)?)
        } else {
            $crate::i18n::filled(
                $key,
                &[$(&$value as &dyn std::fmt::Display),*],
                &[$($((stringify!($name), &$named as &dyn std::fmt::Display)),+)?],
            )
        }
    };
}

/// Runs in every page before its own scripts: the language and its texts. Nothing for Japanese.
pub fn page_script() -> String {
    pack().map_or_else(String::new, script_of)
}

fn script_of(pack: &Pack) -> String {
    let handed = serde_json::json!({ "lang": pack.lang, "texts": pack.texts });
    format!("window.__PATTY_I18N__ = {handed};")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn japanese_reads_as_written() {
        assert!(pack_for("ja").is_none());
        assert_eq!(t("保存"), "保存");
        let (n, name) = (3, "絵");
        assert_eq!(
            tf!("{}枚の{name} ({n})", n + 1; name = name, n = n),
            "4枚の絵 (3)"
        );
    }

    #[test]
    fn values_go_where_the_translation_puts_them() {
        assert_eq!(fill("{} of {}", &[&1, &2], &[]), "1 of 2");
        assert_eq!(
            fill("{1} before {0}: {e}", &[&1, &2], &[("e", &"why")]),
            "2 before 1: why"
        );
        assert_eq!(fill("{unknown} {", &[], &[]), "{unknown} {");
        // A value is never read as a place for another one.
        assert_eq!(fill("{}{e}", &[&"{e}"], &[("e", &"x")]), "{e}x");
    }

    #[test]
    fn a_text_without_a_translation_stays_japanese() {
        let texts = HashMap::from([
            ("保存".into(), "Save".into()),
            ("隠す".into(), String::new()),
        ]);
        let pack = Pack { lang: "en", texts };
        assert_eq!(pack.look_up("保存"), "Save");
        assert_eq!(pack.look_up("隠す"), "隠す");
        assert_eq!(pack.look_up("開く"), "開く");
        assert!(script_of(&pack).contains(r#""保存":"Save""#));
    }

    #[test]
    fn the_choice_goes_before_the_language_of_the_computer() {
        assert_eq!(pick(None, "en"), "en");
        assert_eq!(pick(Some("ja\n"), "en"), "ja");
        assert_eq!(pick(Some("ko"), "en"), "en");
        assert_eq!(pick(Some(""), "ja"), "ja");
    }

    #[test]
    fn a_language_patty_does_not_have_becomes_english() {
        assert_eq!(offered("ja-JP"), "ja");
        assert_eq!(offered("ja"), "ja");
        assert_eq!(offered("en-JP"), "en");
        assert_eq!(offered("ko-KR"), "en");
        assert_eq!(offered("jam"), "en");
        assert_eq!(offered(""), "en");
    }

    #[test]
    fn the_english_texts_can_be_read() {
        assert!(pack_for("en").is_some());
    }
}
