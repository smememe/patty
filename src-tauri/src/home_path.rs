//! Portable home paths in the settings files, and what exported ones leave out.
use crate::config::{Action, Config};
use crate::i18n::t;
use serde_json::Value;

fn windows_path(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':') || path.starts_with("\\\\")
}

fn map_targets(
    config: &mut Config,
    mut map: impl FnMut(&mut String) -> Result<(), String>,
) -> Result<(), String> {
    fn visit(
        action: &mut Action,
        map: &mut impl FnMut(&mut String) -> Result<(), String>,
    ) -> Result<(), String> {
        match action {
            Action::Open { target, .. } => map(target)?,
            Action::Sequence { steps } => {
                for step in steps {
                    visit(step, map)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The same in one that is still being set, with what it was before.
    fn visit_draft(
        draft: &mut Value,
        map: &mut impl FnMut(&mut String) -> Result<(), String>,
    ) -> Result<(), String> {
        match draft {
            Value::Array(items) => items.iter_mut().try_for_each(|v| visit_draft(v, map)),
            Value::Object(fields) => {
                if fields.get("type").is_some_and(|t| t == "open")
                    && let Some(Value::String(target)) = fields.get_mut("target")
                {
                    map(target)?;
                }
                fields.values_mut().try_for_each(|v| visit_draft(v, map))
            }
            _ => Ok(()),
        }
    }

    for profile in &mut config.profiles {
        for binding in profile.bindings.values_mut() {
            for action in [&mut binding.press, &mut binding.long_press]
                .into_iter()
                .flatten()
            {
                visit(action, &mut map)?;
            }
            for draft in [&mut binding.press_draft, &mut binding.long_press_draft]
                .into_iter()
                .flatten()
            {
                visit_draft(draft, &mut map)?;
            }
        }
    }
    Ok(())
}

/// Leaves out what an action was before another kind was chosen for it: that is kept for the user alone.
/// Steps still to be set stay.
pub(crate) fn leave_out_former(config: &mut Config) {
    fn left(mut draft: Value, runs: Option<&Action>) -> Option<Value> {
        // Only a macro has more to show than that.
        for step in draft.get_mut("steps")?.as_array_mut()? {
            step.as_object_mut()?.remove("was");
        }
        let same = serde_json::from_value::<Action>(draft.clone()).ok();
        (same.is_none() || same.as_ref() != runs).then_some(draft)
    }

    for profile in &mut config.profiles {
        for b in profile.bindings.values_mut() {
            b.press_draft = (b.press_draft.take()).and_then(|d| left(d, b.press.as_ref()));
            b.long_press_draft =
                (b.long_press_draft.take()).and_then(|d| left(d, b.long_press.as_ref()));
        }
        profile.bindings.retain(|_, b| !b.is_empty());
    }
}

fn require_home(home: Option<&str>) -> Result<&str, String> {
    home.filter(|path| crate::config::is_absolute_target(path))
        .ok_or_else(|| t("ホームフォルダの場所が分かりません").into())
}

/// Without what a path can have twice or for nothing: `/Users//a/./x` is `/Users/a/x`. `..` stays, as it can cross a link.
fn tidy(path: &str, separator: char) -> String {
    let start = if path.starts_with("\\\\") {
        "\\\\"
    } else if path.starts_with(separator) {
        &path[..1]
    } else {
        ""
    };
    let parts: Vec<_> = (path[start.len()..].split(separator))
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let mut tidied = format!("{start}{}", parts.join(&separator.to_string()));
    if path.ends_with(separator) && !tidied.ends_with(separator) {
        tidied.push(separator);
    }
    tidied
}

/// Whether both name one folder: a Mac opens a path in other letter cases too, and Japanese can be composed in two ways.
#[cfg(unix)]
fn same_folder(a: &str, b: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |path| std::fs::metadata(path).map(|m| (m.dev(), m.ino()));
    matches!((id(a), id(b)), (Ok(a), Ok(b)) if a == b)
}

#[cfg(not(unix))]
fn same_folder(_: &str, _: &str) -> bool {
    false
}

pub(crate) fn shorten(config: &mut Config, home: Option<&str>) -> Result<(), String> {
    let home = require_home(home)?;
    let windows = windows_path(home);
    let normalized = |path: &str| {
        if windows {
            path.replace('/', "\\")
        } else {
            path.to_owned()
        }
    };
    let separator = if windows { '\\' } else { '/' };
    let home = tidy(&normalized(home), separator);
    let home = home.trim_end_matches(separator);
    map_targets(config, |target| {
        // Opening trims the target as well.
        let path = tidy(&normalized(target.trim()), separator);
        // As many folders of it as the home folder has.
        let end = path
            .match_indices(separator)
            .nth(home.matches(separator).count())
            .map_or(path.len(), |(i, _)| i);
        let (base, suffix) = path.split_at(end);
        // Only one beside the home folder is looked up on the disk.
        let parent = |p: &str| p.rsplit_once(separator).map(|(p, _)| p.to_lowercase());
        let equal = if windows {
            base.to_lowercase() == home.to_lowercase()
        } else {
            base == home || (parent(base) == parent(home) && same_folder(base, home))
        };
        if equal && windows {
            // A Mac does not know the other separator.
            *target = format!("~{}", suffix.replace('\\', "/"));
        } else if equal {
            *target = format!("~{suffix}");
        }
        Ok(())
    })
}

/// `config` as it is written for this computer: as it is when the home folder is not known, as saving must not fail for it.
pub(crate) fn portable(config: &Config, home: Option<&str>) -> Config {
    let mut portable = config.clone();
    if shorten(&mut portable, home).is_err() {
        return config.clone();
    }
    portable
}

pub(crate) fn expand(config: &mut Config, home: Option<&str>) -> Result<(), String> {
    map_targets(config, |target| {
        if target == "~" || target.starts_with("~/") || target.starts_with("~\\") {
            let home = require_home(home)?;
            let suffix = &target[1..];
            let separator = if windows_path(home) { '\\' } else { '/' };
            if suffix.is_empty() {
                *target = home.to_owned();
            } else {
                let rest = &suffix[1..];
                // A name on a Mac can have a `\` in it, but then the path does not start with one.
                let rest = if separator == '\\' {
                    rest.replace('/', "\\")
                } else if suffix.starts_with('\\') {
                    rest.replace('\\', "/")
                } else {
                    rest.to_owned()
                };
                *target = format!("{}{separator}{rest}", home.trim_end_matches(separator));
            }
        }
        Ok(())
    })
}
