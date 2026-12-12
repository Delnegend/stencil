//! Checks and synchronizes Bun installation settings.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, Value};

use crate::git::TrackedFiles;
use crate::policy::rust::set_value;
use crate::report::Reporter;

/// Seven days in seconds.
pub const BUN_RELEASE_AGE: i64 = 604_800;

/// Default Bun configuration with a seven-day release age.
pub const DEFAULT_BUNFIG_TOML: &str = "\
[install]
minimumReleaseAge = 604800
";

/// Returns the tracked Bun lockfiles.
fn bun_lockfiles(tracked: &TrackedFiles) -> Vec<&PathBuf> {
    tracked
        .files
        .iter()
        .filter(|p| {
            p.file_name() == Some(OsStr::new("bun.lock"))
                || p.file_name() == Some(OsStr::new("bun.lockb"))
        })
        .collect()
}

/// Reports missing or noncompliant Bun installation settings for tracked lockfiles.
pub fn check_bun(tracked: &TrackedFiles, reporter: &mut Reporter) {
    for lockfile in bun_lockfiles(tracked) {
        let Some(dir) = lockfile.parent() else {
            continue;
        };
        let path = dir.join("bunfig.toml");
        if (tracked.is_git_repo && !tracked.files.contains(&path)) || !path.is_file() {
            reporter.error(
                "config-policy",
                Some(&path),
                "install.minimumReleaseAge: expected a tracked bunfig.toml beside the Bun lockfile",
            );
            continue;
        }
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(err) => {
                reporter.error(
                    "config-policy",
                    Some(&path),
                    &format!("bunfig.toml: cannot read or parse configuration: {err}"),
                );
                continue;
            }
        };
        let doc = match content.parse::<DocumentMut>() {
            Ok(d) => d,
            Err(err) => {
                reporter.error(
                    "config-policy",
                    Some(&path),
                    &format!("bunfig.toml: cannot read or parse configuration: {err}"),
                );
                continue;
            }
        };

        let install = doc.get("install");
        let age_item = install.and_then(|i| i.get("minimumReleaseAge"));
        let age_ok = age_item
            .and_then(Item::as_integer)
            .is_some_and(|val| val == BUN_RELEASE_AGE);
        if !age_ok {
            let actual = age_item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(&path),
                &format!(
                    "install.minimumReleaseAge: actual {actual}; expected integer {BUN_RELEASE_AGE} seconds (7 days)"
                ),
            );
        }

        if let Some(excludes) = install
            .and_then(|i| i.get("minimumReleaseAgeExcludes"))
            .and_then(Item::as_array)
            && !excludes.is_empty()
        {
            reporter.notice(
                "config-policy",
                Some(&path),
                &format!("install.minimumReleaseAgeExcludes: {excludes}"),
            );
        }
    }
}

/// Writes compliant Bun installation settings for tracked lockfiles.
pub fn sync_bun(root: &Path, tracked: &TrackedFiles) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    for lockfile in bun_lockfiles(tracked) {
        let Some(dir) = lockfile.parent() else {
            continue;
        };
        let path = dir.join("bunfig.toml");
        for component in path.ancestors() {
            match std::fs::symlink_metadata(component) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(format!(
                        "refusing to write through symlink '{}'",
                        component.display()
                    ));
                }
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(format!(
                        "failed to inspect '{}': {err}",
                        component.display()
                    ));
                }
            }
        }
        if !path.is_file() {
            std::fs::write(&path, DEFAULT_BUNFIG_TOML)
                .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            written.push(rel);
            continue;
        }

        let original = std::fs::read_to_string(&path)
            .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
        let mut doc: DocumentMut = original
            .parse()
            .map_err(|err| format!("failed to parse '{}': {err}", path.display()))?;
        let age_ok = doc
            .get("install")
            .and_then(|i| i.get("minimumReleaseAge"))
            .and_then(Item::as_integer)
            .is_some_and(|val| val == BUN_RELEASE_AGE);
        if !age_ok {
            if doc.get("install").is_none() {
                doc.insert("install", Item::Table(Table::new()));
            }
            let install = doc
                .get_mut("install")
                .ok_or_else(|| format!("failed to create install table in '{}'", path.display()))?;
            if let Some(table) = install.as_table_mut() {
                set_value(table, "minimumReleaseAge", Value::from(BUN_RELEASE_AGE));
            } else if let Some(table) = install.as_inline_table_mut() {
                table.insert("minimumReleaseAge", Value::from(BUN_RELEASE_AGE));
            } else {
                return Err(format!(
                    "'{}' has a non-table install value",
                    path.display()
                ));
            }
            let updated = doc.to_string();
            if updated != original {
                std::fs::write(&path, updated)
                    .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                written.push(rel);
            }
        }
    }
    Ok(written)
}
