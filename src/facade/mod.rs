//! Generate and check README and license files from facade configuration.

/// Facade configuration parsing and validation.
pub mod config;
/// README and license rendering.
pub mod template;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::facade::config::{Config, LicenseSelection};
use crate::report::Reporter;

/// Oldest copyright year accepted in an existing license file.
const FIRST_LICENSE_YEAR: i32 = 2000;

/// Finds a facade configuration in a directory, preferring `README.yml`.
#[must_use]
pub fn find_facade_file(dir: &Path) -> Option<PathBuf> {
    let short_path = dir.join("README.yml");
    if short_path.is_file() {
        return Some(short_path);
    }
    let long_path = dir.join("README.yaml");
    if long_path.is_file() {
        return Some(long_path);
    }
    None
}

/// Builds the expected README and license files for a configuration and year.
#[must_use]
pub fn files_to_generate(cfg: &Config, year: i32) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert("README.md".to_string(), template::build_readme(cfg));

    if let LicenseSelection::BuiltIn(raw_types) = &cfg.license.selection {
        let types = template::builtin_license_types(raw_types);
        if let Some(fname) = template::builtin_license_filename(cfg, &types) {
            files.insert(
                fname.to_string(),
                template::build_license_combined(cfg, &types, year),
            );
        }
    }

    files
}

/// Builds the expected files for `out_dir`, keeping an earlier copyright year.
///
/// A file that matches the output for a past year stays valid, so that a new
/// year alone never makes generated files outdated.
fn expected_files(cfg: &Config, out_dir: &Path) -> BTreeMap<String, String> {
    let year = template::current_utc_year();
    let mut expected = files_to_generate(cfg, year);
    for (name, content) in &mut expected {
        let Ok(existing) = std::fs::read_to_string(out_dir.join(name)) else {
            continue;
        };
        if existing == *content {
            continue;
        }
        if (FIRST_LICENSE_YEAR..year)
            .rev()
            .any(|past| files_to_generate(cfg, past).get(name) == Some(&existing))
        {
            *content = existing;
        }
    }
    expected
}

/// Returns legacy split license filenames replaced by a combined license file.
fn obsolete_license_files(cfg: &Config) -> Vec<&'static str> {
    let LicenseSelection::BuiltIn(raw_types) = &cfg.license.selection else {
        return Vec::new();
    };
    let types = template::builtin_license_types(raw_types);
    if types.len() <= 1 {
        return Vec::new();
    }
    let target = template::builtin_license_filename(cfg, &types);
    ["LICENSE-MIT", "LICENSE-APACHE"]
        .into_iter()
        .filter(|legacy| !target.is_some_and(|name| name.eq_ignore_ascii_case(legacy)))
        .collect()
}

/// Checks the custom license input without including it among generated outputs.
fn validate_custom_license(cfg: &Config, facade_file: &Path, out_dir: &Path) -> Result<(), String> {
    let LicenseSelection::Custom(custom) = &cfg.license.selection else {
        return Ok(());
    };
    let path = out_dir.join(&custom.file);
    if facade_file
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(&custom.file))
    {
        return Err(format!(
            "custom license '{}' is the configuration file",
            path.display()
        ));
    }
    let metadata = std::fs::symlink_metadata(&path)
        .map_err(|err| format!("cannot access custom license '{}': {err}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "custom license '{}' must be a regular file",
            path.display()
        ));
    }
    let contents = std::fs::read_to_string(&path)
        .map_err(|err| format!("cannot read custom license '{}': {err}", path.display()))?;
    if contents.trim().is_empty() {
        return Err(format!(
            "custom license '{}' must not be empty",
            path.display()
        ));
    }
    Ok(())
}

/// Reads the facade and checks its user-maintained inputs before synchronization.
pub fn load_sync_config(facade_file: &Path) -> Result<Config, String> {
    let data = std::fs::read_to_string(facade_file)
        .map_err(|err| format!("cannot read '{}': {err}", facade_file.display()))?;
    let cfg = Config::parse(&data)
        .map_err(|err| format!("configuration error in '{}': {err}", facade_file.display()))?;
    let out_dir = facade_file
        .parent()
        .ok_or_else(|| format!("'{}' has no parent directory", facade_file.display()))?;
    validate_custom_license(&cfg, facade_file, out_dir)?;
    Ok(cfg)
}

/// Synchronizes generated files beside the configuration and returns changed filenames.
pub fn sync_facade_file(facade_file: &Path, cfg: &Config) -> Result<Vec<String>, String> {
    let out_dir = facade_file
        .parent()
        .ok_or_else(|| format!("'{}' has no parent directory", facade_file.display()))?;
    let expected = expected_files(cfg, out_dir);
    let obsolete = obsolete_license_files(cfg);

    for name in expected.keys() {
        let dest = out_dir.join(name);
        if facade_file
            .file_name()
            .is_some_and(|input| input == name.as_str())
        {
            return Err(format!(
                "generated file '{}' would overwrite the configuration",
                dest.display()
            ));
        }
        match std::fs::symlink_metadata(&dest) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!("generated file '{}' is a symlink", dest.display()));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("cannot inspect '{}': {err}", dest.display())),
        }
    }

    for name in &obsolete {
        let dest = out_dir.join(name);
        match std::fs::symlink_metadata(&dest) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!(
                    "obsolete license file '{}' is a symlink",
                    dest.display()
                ));
            }
            Ok(metadata) if !metadata.is_file() => {
                return Err(format!(
                    "obsolete license file '{}' is not a regular file",
                    dest.display()
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("cannot inspect '{}': {err}", dest.display())),
        }
    }

    let mut written = Vec::new();
    for (name, content) in expected {
        let dest = out_dir.join(&name);
        let unchanged = std::fs::read_to_string(&dest).is_ok_and(|existing| existing == content);
        if !unchanged {
            write_generated_file(&dest, content.as_bytes())?;
            written.push(name);
        }
    }
    for name in obsolete {
        let dest = out_dir.join(name);
        if std::fs::symlink_metadata(&dest).is_ok() {
            std::fs::remove_file(&dest)
                .map_err(|err| format!("failed to remove '{}': {err}", dest.display()))?;
            written.push(format!("{name} (removed)"));
        }
    }
    Ok(written)
}

/// Writes generated content through a uniquely named temporary file.
fn write_generated_file(dest: &Path, content: &[u8]) -> Result<(), String> {
    /// Sequence used to avoid collisions between temporary filenames.
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let parent = dest
        .parent()
        .ok_or_else(|| format!("'{}' has no parent directory", dest.display()))?;
    loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".stencil-{}-{id}.tmp", std::process::id()));
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(format!(
                    "failed to create temporary file for '{}': {err}",
                    dest.display()
                ));
            }
        };
        let result = file.write_all(content).and_then(|()| {
            drop(file);
            std::fs::rename(&temp, dest)
        });
        if let Err(err) = result {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("failed to write '{}': {err}", dest.display()));
        }
        return Ok(());
    }
}

/// Checks the facade configuration and generated files in a directory.
pub fn check_facade_dir(root: &Path, reporter: &mut Reporter) {
    let Some(facade_file) = find_facade_file(root) else {
        reporter.error(
            "facade",
            Some(&root.join("README.yml")),
            "missing README.yml",
        );
        return;
    };
    check_facade_file(&facade_file, reporter);
}

/// Reports configuration errors and missing or outdated generated files.
pub fn check_facade_file(facade_file: &Path, reporter: &mut Reporter) {
    let data = match std::fs::read_to_string(facade_file) {
        Ok(d) => d,
        Err(err) => {
            reporter.error(
                "facade",
                Some(facade_file),
                &format!("cannot read configuration: {err}"),
            );
            return;
        }
    };
    let cfg = match Config::parse(&data) {
        Ok(c) => c,
        Err(err) => {
            reporter.error("facade", Some(facade_file), &err);
            return;
        }
    };
    let Some(out_dir) = facade_file.parent() else {
        reporter.error("facade", Some(facade_file), "path has no parent directory");
        return;
    };
    if let Err(err) = validate_custom_license(&cfg, facade_file, out_dir) {
        reporter.error("facade", Some(facade_file), &err);
        return;
    }
    let expected = expected_files(&cfg, out_dir);

    for (name, content) in expected {
        let dest = out_dir.join(&name);
        if std::fs::symlink_metadata(&dest).is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            reporter.error(
                "facade",
                Some(&dest),
                "generated file must not be a symlink",
            );
            continue;
        }
        match std::fs::read_to_string(&dest) {
            Ok(actual) if actual == content => {}
            Ok(_) => reporter.error(
                "facade",
                Some(&dest),
                &format!(
                    "content differs from {} (run `stencil sync`)",
                    facade_file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ),
            ),
            Err(_) => reporter.error(
                "facade",
                Some(&dest),
                &format!(
                    "missing generated file for {} (run `stencil sync`)",
                    facade_file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ),
            ),
        }
    }

    for name in obsolete_license_files(&cfg) {
        let dest = out_dir.join(name);
        if std::fs::symlink_metadata(&dest).is_ok() {
            reporter.error(
                "facade",
                Some(&dest),
                &format!(
                    "obsolete split license file for {} (run `stencil sync`)",
                    facade_file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ),
            );
        }
    }
}
