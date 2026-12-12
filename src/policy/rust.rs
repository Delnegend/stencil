//! Checks and synchronizes Rust workspace and tooling configuration.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use toml_edit::{DocumentMut, InlineTable, Item, Table, Value};

use crate::git::TrackedFiles;
use crate::report::Reporter;

/// Clippy lint groups that workspace manifests must deny.
pub const CLIPPY_DENIED_GROUPS: [&str; 2] = ["pedantic", "nursery"];

/// Individual Clippy lints that workspace manifests must deny.
pub const CLIPPY_DENIED_LINTS: [&str; 14] = [
    "unwrap_used",
    "expect_used",
    "indexing_slicing",
    "arithmetic_side_effects",
    "unreachable",
    "unimplemented",
    "unchecked_time_subtraction",
    "todo",
    "string_slice",
    "panic_in_result_fn",
    "panic",
    "exit",
    "missing_docs_in_private_items",
    "as_conversions",
];

/// Default Clippy configuration allowing selected operations in tests.
pub const DEFAULT_CLIPPY_TOML: &str = "\
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
allow-indexing-slicing-in-tests = true
";

/// Default Cargo registry and resolver release-age configuration.
pub const DEFAULT_CARGO_CONFIG_TOML: &str = "\
[registry]
# Enforced by Cargo 1.100 and later; the update workflow checks support first.
global-min-publish-age = \"7 days\"

[resolver]
incompatible-publish-age = \"deny\"
";

/// Clippy configuration flags that permit selected operations in tests.
const CLIPPY_TEST_FLAGS: [&str; 4] = [
    "allow-unwrap-in-tests",
    "allow-expect-in-tests",
    "allow-panic-in-tests",
    "allow-indexing-slicing-in-tests",
];

/// Cargo metadata needed to identify workspace manifests.
#[derive(Debug, Deserialize)]
struct CargoMetadata {
    /// Absolute path to the workspace root.
    workspace_root: String,
    /// Package identifiers belonging to the workspace.
    workspace_members: Vec<String>,
    /// Packages described by Cargo metadata.
    packages: Vec<CargoPackage>,
}

/// Package identity and manifest path from Cargo metadata.
#[derive(Debug, Deserialize)]
struct CargoPackage {
    /// Cargo package identifier.
    id: String,
    /// Absolute path to the package manifest.
    manifest_path: String,
}

/// A workspace root manifest and its member manifests.
struct WorkspaceGroup {
    /// Path to the workspace root manifest.
    root_manifest: PathBuf,
    /// Paths to manifests belonging to the workspace.
    members: Vec<PathBuf>,
}

/// Reports Rust workspace and configuration policy violations.
pub fn check_rust(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    for sym in &tracked.symlink_manifests {
        reporter.error(
            "config-policy",
            Some(sym),
            "Cargo.toml: symlink manifests are not allowed",
        );
    }

    if tracked.manifests.is_empty() {
        if tracked.has_rust_sources {
            reporter.error(
                "config-policy",
                Some(root),
                "Cargo.toml: Rust source is tracked but no manifest is tracked",
            );
        }
        return;
    }

    check_clippy_toml(root, tracked, reporter);
    check_config_conflicts(root, tracked, reporter);
    check_cargo_config_toml(root, tracked, reporter);

    let mut parsed_manifests: BTreeMap<PathBuf, DocumentMut> = BTreeMap::new();
    for manifest_path in &tracked.manifests {
        if tracked.symlink_manifests.contains(manifest_path) {
            continue;
        }
        match read_toml_doc(manifest_path) {
            Ok(doc) => {
                parsed_manifests.insert(manifest_path.clone(), doc);
            }
            Err(err) => {
                reporter.error(
                    "config-policy",
                    Some(manifest_path),
                    &format!("Cargo.toml: cannot read or parse manifest: {err}"),
                );
            }
        }
    }

    let workspaces = resolve_workspaces(root, tracked, &parsed_manifests, reporter);
    for ws in workspaces {
        check_workspace(&ws, &parsed_manifests, reporter);
    }
}

/// Synchronizes Rust workspace manifests and tooling configuration.
pub fn sync_rust(root: &Path, tracked: &TrackedFiles) -> Result<Vec<String>, String> {
    if tracked.manifests.is_empty() {
        return Ok(Vec::new());
    }
    validate_config_paths(root, tracked)?;

    let mut written = Vec::new();

    if sync_clippy_toml(root)? {
        written.push("clippy.toml".to_string());
    }
    if sync_cargo_config_toml(root)? {
        written.push(".cargo/config.toml".to_string());
    }

    let mut parsed_manifests: BTreeMap<PathBuf, DocumentMut> = BTreeMap::new();
    for manifest_path in &tracked.manifests {
        if tracked.symlink_manifests.contains(manifest_path) {
            continue;
        }
        let doc = read_toml_doc(manifest_path)
            .map_err(|err| format!("cannot read or parse '{}': {err}", manifest_path.display()))?;
        parsed_manifests.insert(manifest_path.clone(), doc);
    }

    let mut dummy_reporter = Reporter::new(root, crate::report::ResolvedFormat::Human);
    let workspaces = resolve_workspaces(root, tracked, &parsed_manifests, &mut dummy_reporter);
    if dummy_reporter.error_count() > 0 {
        return Err("failed to resolve Cargo workspaces during sync".to_string());
    }

    for ws in workspaces {
        let changed_paths = sync_workspace(&ws, &mut parsed_manifests)?;
        for path in changed_paths {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            written.push(rel);
        }
    }

    Ok(written)
}

/// Reports violations in the root Clippy configuration.
fn check_clippy_toml(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    let path = root.join("clippy.toml");
    if let Err(err) = reject_symlinks(root, &path) {
        reporter.error("config-policy", Some(&path), &err);
        return;
    }
    if (tracked.is_git_repo && !tracked.files.contains(&path)) || !path.is_file() {
        reporter.error(
            "config-policy",
            Some(&path),
            "clippy.toml: expected a tracked file",
        );
        return;
    }
    let doc = match read_toml_doc(&path) {
        Ok(d) => d,
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(&path),
                &format!("clippy.toml: cannot read or parse configuration: {err}"),
            );
            return;
        }
    };
    for key in CLIPPY_TEST_FLAGS {
        match doc.get(key).and_then(Item::as_bool) {
            Some(true) => {}
            Some(false) => reporter.error(
                "config-policy",
                Some(&path),
                &format!("{key}: actual false; expected true"),
            ),
            None => {
                let actual = doc.get(key).map_or_else(
                    || "<missing>".to_string(),
                    |v| v.to_string().trim().to_string(),
                );
                reporter.error(
                    "config-policy",
                    Some(&path),
                    &format!("{key}: actual {actual}; expected true"),
                );
            }
        }
    }
}

/// Returns whether a Cargo publish-age value meets the required minimum.
fn cargo_age_is_seven_days(value: &str) -> bool {
    let mut parts = value.split_whitespace();
    let (Some(amount), Some(unit), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if amount.is_empty() || !amount.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let seconds = match unit {
        "second" | "seconds" => 1u64,
        "minute" | "minutes" => 60,
        "hour" | "hours" => 3_600,
        "day" | "days" => 86_400,
        "week" | "weeks" => 604_800,
        "month" | "months" => 2_592_000,
        _ => return false,
    };
    let amount = amount.bytes().fold(0u64, |n, byte| {
        n.saturating_mul(10)
            .saturating_add(u64::from(byte.saturating_sub(b'0')))
    });
    amount.saturating_mul(seconds) == 604_800
}

/// Reports violations in the root Cargo configuration.
fn check_cargo_config_toml(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    let path = root.join(".cargo/config.toml");
    if let Err(err) = reject_symlinks(root, &path) {
        reporter.error("config-policy", Some(&path), &err);
        return;
    }
    if (tracked.is_git_repo && !tracked.files.contains(&path)) || !path.is_file() {
        reporter.error(
            "config-policy",
            Some(&path),
            ".cargo/config.toml: expected a tracked file",
        );
        return;
    }
    let doc = match read_toml_doc(&path) {
        Ok(d) => d,
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(&path),
                &format!(".cargo/config.toml: cannot read or parse configuration: {err}"),
            );
            return;
        }
    };

    let age = doc
        .get("registry")
        .and_then(|t| t.get("global-min-publish-age"));
    if !age
        .and_then(Item::as_str)
        .is_some_and(cargo_age_is_seven_days)
    {
        let actual = age.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(&path),
            &format!(
                "registry.global-min-publish-age: actual {actual}; expected a duration of exactly \"7 days\" (168 hours)"
            ),
        );
    }
    check_nested_str(
        &doc,
        &path,
        "resolver",
        "incompatible-publish-age",
        "deny",
        reporter,
    );
}

/// Sets a key in a table, keeping the comments around an existing entry.
///
/// `Table::insert` replaces the key and its leading comment, so an existing entry
/// is overwritten in place instead.
pub(super) fn set_value(table: &mut Table, key: &str, mut new: Value) {
    if let Some(item) = table.get_mut(key) {
        if let Some(old) = item.as_value() {
            *new.decor_mut() = old.decor().clone();
        }
        *item = Item::Value(new);
    } else {
        table.insert(key, Item::Value(new));
    }
}

/// Checks a string value in a named TOML section.
fn check_nested_str(
    doc: &DocumentMut,
    path: &Path,
    section: &str,
    key: &str,
    expected: &str,
    reporter: &mut Reporter,
) {
    let item = doc.get(section).and_then(|s| s.get(key));
    match item.and_then(Item::as_str) {
        Some(actual) if actual == expected => {}
        _ => {
            let actual = item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(path),
                &format!("{section}.{key}: actual {actual}; expected '{expected}'"),
            );
        }
    }
}

/// Writes the required Clippy configuration, preserving other settings.
fn sync_clippy_toml(root: &Path) -> Result<bool, String> {
    let path = root.join("clippy.toml");
    reject_symlinks(root, &path)?;
    if !path.is_file() {
        std::fs::write(&path, DEFAULT_CLIPPY_TOML)
            .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
        return Ok(true);
    }

    let original = std::fs::read_to_string(&path)
        .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
    let mut doc: DocumentMut = original
        .parse()
        .map_err(|err| format!("failed to parse '{}': {err}", path.display()))?;
    let mut changed = false;
    for key in CLIPPY_TEST_FLAGS {
        if doc.get(key).and_then(Item::as_bool) != Some(true) {
            doc.insert(key, toml_edit::value(true));
            changed = true;
        }
    }
    if changed {
        let updated = doc.to_string();
        if updated != original {
            std::fs::write(&path, updated)
                .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Writes the required Cargo configuration, preserving other settings.
fn sync_cargo_config_toml(root: &Path) -> Result<bool, String> {
    let path = root.join(".cargo/config.toml");
    reject_symlinks(root, &path)?;
    if !path.is_file() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
        }
        std::fs::write(&path, DEFAULT_CARGO_CONFIG_TOML)
            .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
        return Ok(true);
    }

    let original = std::fs::read_to_string(&path)
        .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
    let mut doc: DocumentMut = original
        .parse()
        .map_err(|err| format!("failed to parse '{}': {err}", path.display()))?;
    if !doc
        .get("registry")
        .and_then(|t| t.get("global-min-publish-age"))
        .and_then(Item::as_str)
        .is_some_and(cargo_age_is_seven_days)
    {
        let reg = ensure_table(doc.as_table_mut(), "registry")?;
        set_value(reg, "global-min-publish-age", Value::from("7 days"));
    }

    if doc
        .get("resolver")
        .and_then(|t| t.get("incompatible-publish-age"))
        .and_then(Item::as_str)
        != Some("deny")
    {
        let res = ensure_table(doc.as_table_mut(), "resolver")?;
        set_value(res, "incompatible-publish-age", Value::from("deny"));
    }

    let updated = doc.to_string();
    if updated != original {
        std::fs::write(&path, updated)
            .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
        return Ok(true);
    }
    Ok(false)
}

/// Loads Cargo metadata for a manifest and reports failures.
fn load_cargo_metadata(
    manifest_path: &Path,
    temp_home: Option<&Path>,
    reporter: &mut Reporter,
) -> Option<CargoMetadata> {
    let mut cmd = Command::new("cargo");
    cmd.args([
        "metadata",
        "--offline",
        "--no-deps",
        "--format-version",
        "1",
        "--manifest-path",
    ])
    .current_dir(manifest_path.parent().unwrap_or_else(|| Path::new(".")))
    .arg(manifest_path)
    .env("CARGO_NET_OFFLINE", "true");
    if let Some(home) = temp_home {
        cmd.env("CARGO_HOME", home);
    }

    let output = match cmd.output() {
        Ok(out) => out,
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(manifest_path),
                &format!("cargo metadata failed to execute: {err}"),
            );
            return None;
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        reporter.error(
            "config-policy",
            Some(manifest_path),
            &format!("cargo metadata failed: {}", stderr.trim()),
        );
        return None;
    }

    match serde_json::from_slice::<CargoMetadata>(&output.stdout) {
        Ok(m) => Some(m),
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(manifest_path),
                &format!("cargo metadata returned invalid JSON: {err}"),
            );
            None
        }
    }
}

/// Resolves tracked manifests into Cargo workspace groups.
fn resolve_workspaces(
    root: &Path,
    tracked: &TrackedFiles,
    parsed: &BTreeMap<PathBuf, DocumentMut>,
    reporter: &mut Reporter,
) -> Vec<WorkspaceGroup> {
    let mut covered = BTreeSet::new();
    let mut groups = Vec::new();
    let temp_home = create_temp_cargo_home();

    for manifest_path in parsed.keys() {
        if covered.contains(manifest_path) {
            continue;
        }
        let Some(metadata) = load_cargo_metadata(
            manifest_path,
            temp_home.as_ref().ok().map(PathBuf::as_path),
            reporter,
        ) else {
            continue;
        };

        let ws_root_dir = PathBuf::from(&metadata.workspace_root);
        let ws_root_manifest = ws_root_dir
            .canonicalize()
            .unwrap_or(ws_root_dir)
            .join("Cargo.toml");

        let member_ids: BTreeSet<&str> = metadata
            .workspace_members
            .iter()
            .map(String::as_str)
            .collect();

        let members: Vec<PathBuf> = metadata
            .packages
            .iter()
            .filter(|pkg| member_ids.contains(pkg.id.as_str()))
            .map(|pkg| {
                let p = PathBuf::from(&pkg.manifest_path);
                p.canonicalize().unwrap_or(p)
            })
            .collect();

        if members.len() != member_ids.len() {
            reporter.error(
                "config-policy",
                Some(manifest_path),
                "cargo metadata omitted workspace member packages",
            );
            continue;
        }

        let mut valid = true;
        let mut all_paths = Vec::with_capacity(members.len().saturating_add(1));
        all_paths.push(ws_root_manifest.clone());
        all_paths.extend(members.iter().cloned());

        for member_path in &all_paths {
            if !member_path.starts_with(root) {
                reporter.error(
                    "config-policy",
                    Some(manifest_path),
                    &format!(
                        "workspace manifest outside checkout: {}",
                        member_path.display()
                    ),
                );
                valid = false;
            } else if tracked.is_git_repo && !tracked.manifests.contains(member_path) {
                reporter.error(
                    "config-policy",
                    Some(member_path),
                    "Cargo.toml: workspace root or member is not tracked",
                );
                valid = false;
            } else if !parsed.contains_key(member_path) {
                valid = false;
            }
        }

        for p in all_paths {
            covered.insert(p);
        }

        if valid {
            groups.push(WorkspaceGroup {
                root_manifest: ws_root_manifest,
                members,
            });
        }
    }

    if let Ok(home) = temp_home {
        let _ = std::fs::remove_dir_all(home);
    }

    groups
}

/// Creates an isolated temporary Cargo home for metadata queries.
fn create_temp_cargo_home() -> Result<PathBuf, std::io::Error> {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("stencil-cargo-{pid}-{nanos}"));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Checks a workspace's manifests and inherited lint configuration.
fn check_workspace(
    ws: &WorkspaceGroup,
    parsed: &BTreeMap<PathBuf, DocumentMut>,
    reporter: &mut Reporter,
) {
    let Some(root_doc) = parsed.get(&ws.root_manifest) else {
        return;
    };

    check_release_profile(&ws.root_manifest, root_doc, reporter);

    for member in &ws.members {
        let Some(member_doc) = parsed.get(member) else {
            continue;
        };
        let lints_item = member_doc.get("lints");
        let inherits_workspace = lints_item
            .and_then(|l| l.get("workspace"))
            .and_then(Item::as_bool)
            == Some(true);

        let (lint_path, prefix, clippy_item, rust_item) = if inherits_workspace {
            if let Some(tbl) = lints_item.and_then(Item::as_table_like)
                && tbl.len() != 1
            {
                reporter.error(
                    "config-policy",
                    Some(member),
                    "lints.workspace: inherited lints conflict with local lint entries",
                );
            }
            let ws_lints = root_doc.get("workspace").and_then(|w| w.get("lints"));
            (
                &ws.root_manifest,
                "workspace.lints",
                ws_lints.and_then(|l| l.get("clippy")),
                ws_lints.and_then(|l| l.get("rust")),
            )
        } else {
            (
                member,
                "lints",
                lints_item.and_then(|l| l.get("clippy")),
                lints_item.and_then(|l| l.get("rust")),
            )
        };

        check_clippy_lints(
            lint_path,
            &format!("{prefix}.clippy"),
            clippy_item,
            reporter,
        );
        check_missing_docs(lint_path, prefix, rust_item, reporter);
    }
}

/// Checks the workspace root's release profile settings.
fn check_release_profile(root_manifest: &Path, doc: &DocumentMut, reporter: &mut Reporter) {
    let release = doc.get("profile").and_then(|p| p.get("release"));

    if let Some(opt) = release.and_then(|r| r.get("opt-level"))
        && opt.as_integer() != Some(3)
    {
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!(
                "profile.release.opt-level: actual {}; expected 3 (or omitted)",
                opt.to_string().trim()
            ),
        );
    }

    let lto = release.and_then(|r| r.get("lto"));
    if lto.and_then(Item::as_str) != Some("thin") {
        let actual = lto.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!("profile.release.lto: actual {actual}; expected \"thin\""),
        );
    }

    let cgu = release.and_then(|r| r.get("codegen-units"));
    if cgu.and_then(Item::as_integer) != Some(1) {
        let actual = cgu.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!("profile.release.codegen-units: actual {actual}; expected 1"),
        );
    }

    let strip = release.and_then(|r| r.get("strip"));
    let strip_ok = strip.and_then(Item::as_bool) == Some(true)
        || strip.and_then(Item::as_str) == Some("symbols");
    if !strip_ok {
        let actual = strip.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!("profile.release.strip: actual {actual}; expected true or \"symbols\""),
        );
    }
}

/// Extracts a lint level and priority from a TOML lint specification.
fn parse_lint_spec(item: &Item) -> Option<(&str, i64)> {
    if let Some(level) = item.as_str() {
        return Some((level, 0));
    }
    let tbl = item.as_table_like()?;
    let mut level: Option<&str> = None;
    let mut priority: i64 = 0;
    for (k, v) in tbl.iter() {
        match k {
            "level" => level = v.as_str(),
            "priority" => priority = v.as_integer()?,
            _ => return None,
        }
    }
    Some((level?, priority))
}

/// Reports missing or incorrectly configured required Clippy lints.
fn check_clippy_lints(
    lint_path: &Path,
    prefix: &str,
    clippy_item: Option<&Item>,
    reporter: &mut Reporter,
) {
    let clippy_tbl = clippy_item.and_then(Item::as_table_like);
    let mut priorities: BTreeMap<&str, i64> = BTreeMap::new();

    for key in CLIPPY_DENIED_GROUPS {
        let item = clippy_tbl.and_then(|t| t.get(key));
        let valid = item
            .and_then(parse_lint_spec)
            .filter(|&(lvl, prio)| lvl == "deny" && prio <= -1);
        if let Some((_, prio)) = valid {
            priorities.insert(key, prio);
        } else {
            let actual = item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(lint_path),
                &format!(
                    "{prefix}.{key}: actual {actual}; expected deny with integer priority <= -1"
                ),
            );
        }
    }

    for key in CLIPPY_DENIED_LINTS {
        let item = clippy_tbl.and_then(|t| t.get(key));
        let valid = item
            .and_then(parse_lint_spec)
            .filter(|&(lvl, _)| lvl == "deny" || lvl == "forbid");
        if let Some((_, prio)) = valid {
            priorities.insert(key, prio);
        } else {
            let actual = item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(lint_path),
                &format!(
                    "{prefix}.{key}: actual {actual}; expected deny or forbid with integer priority higher than both groups"
                ),
            );
        }
    }

    for key in CLIPPY_DENIED_LINTS {
        if let Some(&lint_prio) = priorities.get(key) {
            let lower_than_group = CLIPPY_DENIED_GROUPS.iter().any(|group| {
                priorities
                    .get(group)
                    .is_some_and(|&group_prio| lint_prio <= group_prio)
            });
            if lower_than_group {
                reporter.error(
                    "config-policy",
                    Some(lint_path),
                    &format!(
                        "{prefix}.{key}.priority: actual {lint_prio}; expected higher than both group priorities"
                    ),
                );
            }
        }
    }
}

/// Reports an absent or insufficient Rust missing-docs lint.
fn check_missing_docs(
    lint_path: &Path,
    prefix: &str,
    rust_item: Option<&Item>,
    reporter: &mut Reporter,
) {
    let item = rust_item
        .and_then(Item::as_table_like)
        .and_then(|table| table.get("missing_docs"));
    if !item
        .and_then(parse_lint_spec)
        .is_some_and(|(level, _)| level == "deny" || level == "forbid")
    {
        let actual = item.map_or_else(
            || "<missing>".to_string(),
            |value| value.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(lint_path),
            &format!("{prefix}.rust.missing_docs: actual {actual}; expected deny or forbid"),
        );
    }
}

/// Updates workspace manifests with required Rust policy settings.
fn sync_workspace(
    ws: &WorkspaceGroup,
    parsed: &mut BTreeMap<PathBuf, DocumentMut>,
) -> Result<Vec<PathBuf>, String> {
    let mut changed_files = Vec::new();
    let is_multi_member_workspace = parsed
        .get(&ws.root_manifest)
        .is_some_and(|doc| doc.get("workspace").is_some());

    if let Some(root_doc) = parsed.get_mut(&ws.root_manifest) {
        let before = root_doc.to_string();
        patch_release_profile(root_doc)?;
        if is_multi_member_workspace {
            let ws_tbl = ensure_table(root_doc.as_table_mut(), "workspace")?;
            let lints_tbl = ensure_implicit_table(ws_tbl, "lints")?;
            let clippy_tbl = ensure_table(lints_tbl, "clippy")?;
            patch_clippy_lints(clippy_tbl);
            let rust_tbl = ensure_table(lints_tbl, "rust")?;
            patch_missing_docs(rust_tbl);
        }
        let after = root_doc.to_string();
        if after != before {
            std::fs::write(&ws.root_manifest, &after).map_err(|err| {
                format!("failed to write '{}': {err}", ws.root_manifest.display())
            })?;
            changed_files.push(ws.root_manifest.clone());
        }
    }

    for member in &ws.members {
        let Some(member_doc) = parsed.get_mut(member) else {
            continue;
        };
        let before = member_doc.to_string();
        let lints = member_doc.get("lints");
        let inherits = lints
            .and_then(|l| l.get("workspace"))
            .and_then(Item::as_bool)
            == Some(true);
        if inherits {
            if lints
                .and_then(Item::as_table_like)
                .is_some_and(|t| t.len() != 1)
            {
                return Err(format!(
                    "{}: lints.workspace conflicts with local lint entries",
                    member.display()
                ));
            }
            if !is_multi_member_workspace {
                return Err(format!(
                    "{}: lints.workspace requires a workspace",
                    member.display()
                ));
            }
        } else if is_multi_member_workspace && lints.is_none() {
            let lints_tbl = ensure_table(member_doc.as_table_mut(), "lints")?;
            lints_tbl.insert("workspace", toml_edit::value(true));
        } else {
            let lints_tbl = ensure_implicit_table(member_doc.as_table_mut(), "lints")?;
            if lints_tbl.contains_key("workspace") {
                return Err(format!(
                    "{}: cannot combine lints.workspace with local lints",
                    member.display()
                ));
            }
            let clippy_tbl = ensure_table(lints_tbl, "clippy")?;
            patch_clippy_lints(clippy_tbl);
            let rust_tbl = ensure_table(lints_tbl, "rust")?;
            patch_missing_docs(rust_tbl);
        }

        let after = member_doc.to_string();
        if after != before {
            std::fs::write(member, &after)
                .map_err(|err| format!("failed to write '{}': {err}", member.display()))?;
            if !changed_files.contains(member) {
                changed_files.push(member.clone());
            }
        }
    }

    Ok(changed_files)
}

/// Updates the release profile with required settings.
fn patch_release_profile(doc: &mut DocumentMut) -> Result<(), String> {
    let profile_tbl = ensure_implicit_table(doc.as_table_mut(), "profile")?;
    let release_tbl = ensure_table(profile_tbl, "release")?;

    if let Some(opt) = release_tbl.get("opt-level")
        && opt.as_integer() != Some(3)
    {
        release_tbl.insert("opt-level", toml_edit::value(3));
    }
    if release_tbl.get("lto").and_then(Item::as_str) != Some("thin") {
        release_tbl.insert("lto", toml_edit::value("thin"));
    }
    if release_tbl.get("codegen-units").and_then(Item::as_integer) != Some(1) {
        release_tbl.insert("codegen-units", toml_edit::value(1));
    }
    let strip_ok = release_tbl.get("strip").and_then(Item::as_bool) == Some(true)
        || release_tbl.get("strip").and_then(Item::as_str) == Some("symbols");
    if !strip_ok {
        release_tbl.insert("strip", toml_edit::value(true));
    }
    Ok(())
}

/// Updates the Clippy lint table with required lint levels and priorities.
fn patch_clippy_lints(clippy_tbl: &mut Table) {
    let mut max_group_prio: i64 = i64::MIN;
    for key in CLIPPY_DENIED_GROUPS {
        let valid = clippy_tbl
            .get(key)
            .and_then(parse_lint_spec)
            .filter(|&(lvl, prio)| lvl == "deny" && prio <= -1);
        if let Some((_, prio)) = valid {
            if prio > max_group_prio {
                max_group_prio = prio;
            }
        } else {
            max_group_prio = max_group_prio.max(-1);
            let mut inline = InlineTable::new();
            inline.insert("level", Value::from("deny"));
            inline.insert("priority", Value::from(-1));
            clippy_tbl.insert(key, Item::Value(Value::InlineTable(inline)));
        }
    }

    for key in CLIPPY_DENIED_LINTS {
        let spec = clippy_tbl.get(key).and_then(parse_lint_spec);
        let valid = spec
            .is_some_and(|(lvl, prio)| (lvl == "deny" || lvl == "forbid") && prio > max_group_prio);
        if !valid {
            let level = if spec.is_some_and(|(lvl, _)| lvl == "forbid") {
                "forbid"
            } else {
                "deny"
            };
            let priority = max_group_prio.saturating_add(1);
            if priority <= 0 {
                clippy_tbl.insert(key, toml_edit::value(level));
            } else {
                let mut inline = InlineTable::new();
                inline.insert("level", Value::from(level));
                inline.insert("priority", Value::from(priority));
                clippy_tbl.insert(key, Item::Value(Value::InlineTable(inline)));
            }
        }
    }
}

/// Denies missing public documentation while retaining valid lint priorities.
fn patch_missing_docs(rust_tbl: &mut Table) {
    let spec = rust_tbl.get("missing_docs").and_then(parse_lint_spec);
    if !spec.is_some_and(|(level, _)| level == "deny" || level == "forbid") {
        if let Some((_, priority)) = spec.filter(|(_, priority)| *priority != 0) {
            let mut inline = InlineTable::new();
            inline.insert("level", Value::from("deny"));
            inline.insert("priority", Value::from(priority));
            rust_tbl.insert("missing_docs", Item::Value(Value::InlineTable(inline)));
        } else {
            rust_tbl.insert("missing_docs", toml_edit::value("deny"));
        }
    }
}

/// Returns a named table, creating it when absent.
fn ensure_table<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut Table, String> {
    if !parent.contains_key(key) {
        parent.insert(key, Item::Table(Table::new()));
    }
    if parent
        .get(key)
        .is_some_and(|item| item.as_inline_table().is_some())
    {
        let item = parent
            .remove(key)
            .ok_or_else(|| format!("{key}: expected a table"))?;
        let table = item
            .into_table()
            .map_err(|_| format!("{key}: expected a table"))?;
        parent.insert(key, Item::Table(table));
    }
    parent
        .get_mut(key)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| format!("{key}: expected a table; cannot preserve existing value"))
}

/// Returns a named implicit table, creating it when absent.
fn ensure_implicit_table<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut Table, String> {
    if !parent.contains_key(key) {
        let mut table = Table::new();
        table.set_implicit(true);
        parent.insert(key, Item::Table(table));
    }
    ensure_table(parent, key)
}

/// Finds configuration files that conflict with managed root configuration.
// Reject conflicting configuration rather than deleting user-owned files or pretending
// the managed root configuration is the one Cargo or Clippy will use.
fn config_conflicts(root: &Path, tracked: &TrackedFiles) -> Vec<PathBuf> {
    let mut candidates = BTreeSet::new();
    candidates.insert(root.join(".cargo/config"));
    candidates.insert(root.join(".clippy.toml"));
    for path in tracked.files.iter().chain(tracked.manifests.iter()) {
        if path != &root.join("clippy.toml") && path != &root.join(".cargo/config.toml") {
            let name = path.file_name().and_then(|n| n.to_str());
            if matches!(name, Some("clippy.toml" | ".clippy.toml"))
                || (matches!(name, Some("config" | "config.toml"))
                    && path
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|n| n == ".cargo"))
            {
                candidates.insert(path.clone());
            }
        }
        let mut dir = path.parent();
        while let Some(current) = dir {
            if !current.starts_with(root) || current == root {
                break;
            }
            candidates.insert(current.join("clippy.toml"));
            candidates.insert(current.join(".clippy.toml"));
            candidates.insert(current.join(".cargo/config"));
            candidates.insert(current.join(".cargo/config.toml"));
            dir = current.parent();
        }
    }
    candidates
        .into_iter()
        .filter(|path| {
            if path.symlink_metadata().is_err() {
                return false;
            }
            if path == &root.join(".cargo/config") || path == &root.join(".clippy.toml") {
                return true;
            }
            let Ok(doc) = read_toml_doc(path) else {
                return true;
            };
            if path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == ".cargo")
            {
                let age = doc
                    .get("registry")
                    .and_then(|t| t.get("global-min-publish-age"));
                let resolver = doc
                    .get("resolver")
                    .and_then(|t| t.get("incompatible-publish-age"));
                age.is_some_and(|v| !v.as_str().is_some_and(cargo_age_is_seven_days))
                    || resolver.is_some_and(|v| v.as_str() != Some("deny"))
            } else {
                CLIPPY_TEST_FLAGS
                    .iter()
                    .any(|key| doc.get(key).and_then(Item::as_bool) != Some(true))
            }
        })
        .collect()
}

/// Rejects symbolic links along a managed configuration path.
fn reject_symlinks(root: &Path, path: &Path) -> Result<(), String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| format!("{}: outside checkout", path.display()))?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!(
                    "{}: symlinks are not allowed in managed configuration paths",
                    current.display()
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(err) => return Err(format!("cannot inspect '{}': {err}", current.display())),
        }
    }
    Ok(())
}

/// Validates managed configuration paths before writing them.
fn validate_config_paths(root: &Path, tracked: &TrackedFiles) -> Result<(), String> {
    reject_symlinks(root, &root.join("clippy.toml"))?;
    reject_symlinks(root, &root.join(".cargo/config.toml"))?;
    if let Some(path) = config_conflicts(root, tracked).first() {
        return Err(format!(
            "{}: conflicting Cargo or Clippy configuration; resolve it manually",
            path.display()
        ));
    }
    Ok(())
}

/// Reports configuration files that conflict with managed root configuration.
fn check_config_conflicts(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    for path in config_conflicts(root, tracked) {
        reporter.error("config-policy", Some(&path), "conflicting Cargo or Clippy configuration may override managed policy; resolve it manually");
    }
}

/// Reads and parses a TOML document from disk.
fn read_toml_doc(path: &Path) -> Result<DocumentMut, String> {
    let content = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
    content
        .parse::<DocumentMut>()
        .map_err(|err| err.to_string())
}
