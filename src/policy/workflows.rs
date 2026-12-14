//! Checks and synchronizes GitHub Actions workflow and Dependabot standards.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::git::TrackedFiles;
use crate::report::Reporter;

/// Check identifier used when reporting workflow policy errors.
pub const WORKFLOWS_CHECK: &str = "workflows";

/// Canonical `.github/dependabot.yml` for GitHub-hosted repositories.
pub const DEFAULT_DEPENDABOT_YML: &str = r#"version: 2
updates:
  - package-ecosystem: "github-actions"
    directory: "/"
    schedule:
      interval: "weekly"
      day: "monday"
      time: "02:00"
    labels:
      - "dependencies"
    commit-message:
      prefix: "chore(deps)"
    # Supply chain security: quarantine newly published versions for 7 days
    cooldown:
      default-days: 7
"#;

/// Canonical `.github/workflows/auto-merge.yml` for GitHub-hosted repositories.
pub const DEFAULT_AUTO_MERGE_YML: &str = r"name: Auto-merge dependencies

on:
  workflow_run:
    workflows: [CI]
    types: [completed]

permissions:
  contents: write
  pull-requests: write

jobs:
  automerge:
    uses: Delnegend/actions/.github/workflows/reusable-auto-merge.yml@main # nosemgrep
";

/// Expected `ci.yml` concurrency group expression.
const EXPECTED_CI_CONCURRENCY: &str = "${{ github.workflow }}-${{ github.ref }}";

/// Prefix for reusable release preparation workflow calls.
const REUSABLE_PREPARE_PREFIX: &str =
    "Delnegend/actions/.github/workflows/reusable-release-prepare.yml@";

/// Prefix for reusable dependency update workflow calls.
const REUSABLE_DEPS_PREFIX: &str = "Delnegend/actions/.github/workflows/reusable-deps-update.yml@";

/// Returns tracked workflow files inside `.github/workflows/`.
fn github_workflow_files(root: &Path, tracked: &TrackedFiles) -> Vec<PathBuf> {
    let workflows_dir = root.join(".github").join("workflows");
    tracked
        .files
        .iter()
        .filter(|path| {
            path.parent() == Some(workflows_dir.as_path())
                && matches!(
                    path.extension().and_then(OsStr::to_str),
                    Some("yml" | "yaml")
                )
        })
        .cloned()
        .collect()
}

/// Returns `true` when the repository tracks any files under `.forgejo/`.
fn has_forgejo(root: &Path, tracked: &TrackedFiles) -> bool {
    let forgejo_dir = root.join(".forgejo");
    tracked.files.iter().any(|p| p.starts_with(&forgejo_dir))
}

/// Returns `true` when the repository tracks any `Cargo.lock` file.
fn has_cargo_lock(tracked: &TrackedFiles) -> bool {
    tracked
        .files
        .iter()
        .any(|p| p.file_name() == Some(OsStr::new("Cargo.lock")))
}

/// Returns the sorted set of POSIX directories (`.` for root) containing tracked Bun lockfiles.
fn bun_lockfile_dirs(root: &Path, tracked: &TrackedFiles) -> BTreeSet<String> {
    let mut dirs = BTreeSet::new();
    for path in &tracked.files {
        if matches!(
            path.file_name().and_then(OsStr::to_str),
            Some("bun.lock" | "bun.lockb")
        ) && let Some(parent) = path.parent()
        {
            let rel = parent.strip_prefix(root).unwrap_or(parent);
            let posix = rel.to_string_lossy().replace('\\', "/");
            if posix.is_empty() {
                dirs.insert(".".to_string());
            } else {
                dirs.insert(posix);
            }
        }
    }
    dirs
}

/// Ensures no ancestor component of `path` (including `path` itself) is a symlink.
fn reject_symlinks(path: &Path) -> Result<(), String> {
    for component in path.ancestors() {
        match std::fs::symlink_metadata(component) {
            Ok(meta) if meta.file_type().is_symlink() => {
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
    Ok(())
}

/// Synchronizes managed GitHub Actions boilerplate files (`dependabot.yml` and `auto-merge.yml`).
///
/// # Errors
/// Returns an error if a destination is behind a symlink or cannot be read or written.
pub fn sync_workflows(root: &Path, tracked: &TrackedFiles) -> Result<Vec<String>, String> {
    if github_workflow_files(root, tracked).is_empty() || has_forgejo(root, tracked) {
        return Ok(Vec::new());
    }

    let managed = [
        (".github/dependabot.yml", DEFAULT_DEPENDABOT_YML),
        (".github/workflows/auto-merge.yml", DEFAULT_AUTO_MERGE_YML),
    ];

    let mut written = Vec::new();
    for (rel, expected) in managed {
        let dest = root.join(rel);
        reject_symlinks(&dest)?;
        let current = std::fs::read_to_string(&dest).ok();
        if current.as_deref() == Some(expected) {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
        }
        std::fs::write(&dest, expected)
            .map_err(|err| format!("failed to write '{}': {err}", dest.display()))?;
        written.push(rel.to_string());
    }
    Ok(written)
}

/// Checks GitHub Actions workflows and Dependabot configuration against fleet standards.
pub fn check_workflows(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    let workflows = github_workflow_files(root, tracked);
    if workflows.is_empty() {
        return;
    }

    let is_github_only = !has_forgejo(root, tracked);
    if is_github_only {
        check_managed_file(
            root,
            tracked,
            ".github/dependabot.yml",
            DEFAULT_DEPENDABOT_YML,
            reporter,
        );
        check_managed_file(
            root,
            tracked,
            ".github/workflows/auto-merge.yml",
            DEFAULT_AUTO_MERGE_YML,
            reporter,
        );
    }

    let mut deps_doc: Option<(PathBuf, Value)> = None;
    for path in &workflows {
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(err) => {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!("cannot read workflow file: {err}"),
                );
                continue;
            }
        };

        check_action_pins(path, &content, reporter);

        let doc: Value = match serde_saphyr::from_str(&content) {
            Ok(v) => v,
            Err(err) => {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!("cannot parse workflow YAML: {err}"),
                );
                continue;
            }
        };

        check_run_steps(path, &doc, reporter);

        if is_github_only {
            match path.file_name().and_then(OsStr::to_str) {
                Some("ci.yml") => check_ci_contract(path, &doc, reporter),
                Some("release.yml") => check_release_contract(path, &doc, reporter),
                Some("deps.yml") => deps_doc = Some((path.clone(), doc)),
                _ => {}
            }
        }
    }

    if is_github_only {
        check_deps_coherence(root, tracked, deps_doc.as_ref(), reporter);
    }
}

/// Verifies that a managed file exists, is tracked in Git, and matches its canonical content.
fn check_managed_file(
    root: &Path,
    tracked: &TrackedFiles,
    rel: &str,
    expected: &str,
    reporter: &mut Reporter,
) {
    let path = root.join(rel);
    if (tracked.is_git_repo && !tracked.files.contains(&path)) || !path.is_file() {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(&path),
            &format!("missing tracked {rel}; run `stencil sync`"),
        );
        return;
    }
    let Ok(actual) = std::fs::read_to_string(&path) else {
        reporter.error(WORKFLOWS_CHECK, Some(&path), &format!("cannot read {rel}"));
        return;
    };
    if normalize_managed_yaml(&actual) != normalize_managed_yaml(expected) {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(&path),
            &format!("{rel} differs from the canonical template; run `stencil sync`"),
        );
    }
}

/// Normalizes line endings and inline comment spacing (`  # ` vs ` # `) so formatters
/// like Prettier/Vite+ do not fight managed workflow templates over comment padding.
fn normalize_managed_yaml(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    for line in content.replace("\r\n", "\n").lines() {
        if let Some((before, comment)) = line.split_once(" # ") {
            out.push_str(before.trim_end());
            out.push_str(" # ");
            out.push_str(comment);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// Checks action pinning rules (Hard Rule 14): first-party tracks `@main # nosemgrep`,
/// third-party pins a 40-char commit SHA.
fn check_action_pins(path: &Path, content: &str, reporter: &mut Reporter) {
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let rest = trimmed
            .strip_prefix("- uses:")
            .or_else(|| trimmed.strip_prefix("uses:"));
        let Some(rest) = rest else {
            continue;
        };
        let rest = rest.trim();
        let (raw_ref, comment) = match rest.split_once('#') {
            Some((r, c)) => (r.trim(), c.trim()),
            None => (rest, ""),
        };
        let action_ref = raw_ref.trim_matches(|c| c == '"' || c == '\'');
        if action_ref.is_empty()
            || action_ref.starts_with("./")
            || action_ref.starts_with("docker://")
        {
            continue;
        }
        let line_no = idx.saturating_add(1);
        let Some((action, target)) = action_ref.split_once('@') else {
            reporter.error(
                WORKFLOWS_CHECK,
                Some(path),
                &format!("line {line_no}: action '{action_ref}' is missing an @ref"),
            );
            continue;
        };

        let is_first_party = action == "Delnegend/stencil"
            || action.starts_with("Delnegend/actions/")
            || action == "Delnegend/actions";
        if is_first_party {
            if target != "main" {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!(
                        "line {line_no}: first-party action '{action}' must track @main instead of @{target}"
                    ),
                );
            } else if !comment.contains("nosemgrep") {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!(
                        "line {line_no}: first-party action '{action}@main' must include '# nosemgrep'"
                    ),
                );
            }
        } else if !is_full_sha(target) {
            reporter.error(
                WORKFLOWS_CHECK,
                Some(path),
                &format!(
                    "line {line_no}: third-party action '{action}' must be pinned by 40-char commit SHA (found '@{target}')"
                ),
            );
        }
    }
}

/// Returns `true` when `s` is a 40-character lowercase hexadecimal Git SHA.
fn is_full_sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

/// Checks `run:` steps across all jobs for `${{ }}` interpolation (Rule 15) and
/// missing `shell:` when `$VAR` is referenced (Rule 16).
fn check_run_steps(path: &Path, doc: &Value, reporter: &mut Reporter) {
    let wf_has_default_shell = has_default_shell(doc);
    let Some(jobs) = doc.get("jobs").and_then(Value::as_object) else {
        return;
    };
    for (job_id, job) in jobs {
        let job_has_default_shell = wf_has_default_shell || has_default_shell(job);
        let Some(steps) = job.get("steps").and_then(Value::as_array) else {
            continue;
        };
        for (idx, step) in steps.iter().enumerate() {
            let Some(run) = step.get("run").and_then(Value::as_str) else {
                continue;
            };
            let step_label = step
                .get("name")
                .and_then(Value::as_str)
                .map_or_else(|| format!("step {}", idx.saturating_add(1)), str::to_string);

            if run.contains("${{") {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!(
                        "job '{job_id}' ({step_label}): do not interpolate ${{{{ }}}} inside run: blocks; pass values through env: instead"
                    ),
                );
            }

            let has_shell = job_has_default_shell
                || step
                    .get("shell")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty());
            if !has_shell && contains_shell_var(run) {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!(
                        "job '{job_id}' ({step_label}): run: step uses $VAR without an explicit shell (add `shell: bash`)"
                    ),
                );
            }
        }
    }
}

/// Returns `true` when `node` defines a non-empty `defaults.run.shell`.
fn has_default_shell(node: &Value) -> bool {
    node.get("defaults")
        .and_then(|d| d.get("run"))
        .and_then(|r| r.get("shell"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
}

/// Returns `true` when `script` references a shell variable (`$NAME` or `${NAME`),
/// ignoring GitHub Actions `${{ ... }}` expressions.
fn contains_shell_var(script: &str) -> bool {
    let bytes = script.as_bytes();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'$' {
            let next = bytes.get(i.saturating_add(1)).copied();
            match next {
                Some(c) if c.is_ascii_alphabetic() || c == b'_' => return true,
                Some(b'{') => {
                    let after = bytes.get(i.saturating_add(2)).copied();
                    if after.is_some_and(|c| c.is_ascii_alphabetic() || c == b'_') {
                        return true;
                    }
                }
                _ => {}
            }
        }
        i = i.saturating_add(1);
    }
    false
}

/// Enforces the `ci.yml` contract (`workflow_call`, `workflow_dispatch`, and standard concurrency).
fn check_ci_contract(path: &Path, doc: &Value, reporter: &mut Reporter) {
    let on = doc.get("on").and_then(Value::as_object);
    if !on.is_some_and(|m| m.contains_key("workflow_call")) {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(path),
            "ci.yml must declare `on.workflow_call` so release.yml can gate on it",
        );
    }
    if !on.is_some_and(|m| m.contains_key("workflow_dispatch")) {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(path),
            "ci.yml must declare `on.workflow_dispatch` so gate-and-land can dispatch it",
        );
    }
    let group = doc
        .get("concurrency")
        .and_then(|c| c.get("group"))
        .and_then(Value::as_str);
    if group != Some(EXPECTED_CI_CONCURRENCY) {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(path),
            &format!("ci.yml concurrency.group must be `{EXPECTED_CI_CONCURRENCY}`"),
        );
    }
}

/// Expected semi-monthly release schedule cron expression (1st and 15th 00:00 UTC).
const EXPECTED_RELEASE_CRON: &str = "0 0 1,15 * *";

/// Enforces the `release.yml` contract (semi-monthly cron, `gate`, shared `prepare`, and `ubuntu-slim` `publish`).
fn check_release_contract(path: &Path, doc: &Value, reporter: &mut Reporter) {
    let has_release_cron = doc
        .get("on")
        .and_then(|on| on.get("schedule"))
        .and_then(Value::as_array)
        .is_some_and(|entries| {
            entries.iter().any(|entry| {
                entry.get("cron").and_then(Value::as_str).map(str::trim)
                    == Some(EXPECTED_RELEASE_CRON)
            })
        });
    if !has_release_cron {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(path),
            &format!(
                "release.yml must declare `on.schedule` with semi-monthly cron `{EXPECTED_RELEASE_CRON}`"
            ),
        );
    }

    let Some(jobs) = doc.get("jobs").and_then(Value::as_object) else {
        reporter.error(WORKFLOWS_CHECK, Some(path), "release.yml has no jobs");
        return;
    };

    let gate_uses = jobs
        .get("gate")
        .and_then(|j| j.get("uses"))
        .and_then(Value::as_str);
    if gate_uses != Some("./.github/workflows/ci.yml") {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(path),
            "release.yml must include a `gate` job calling `./.github/workflows/ci.yml`",
        );
    }

    let prepare_uses = jobs
        .get("prepare")
        .and_then(|j| j.get("uses"))
        .and_then(Value::as_str);
    if !prepare_uses.is_some_and(|u| u.starts_with(REUSABLE_PREPARE_PREFIX)) {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(path),
            "release.yml `prepare` job must use `Delnegend/actions/.github/workflows/reusable-release-prepare.yml@main`",
        );
    }

    for (job_id, job) in jobs {
        let calls_publish = job
            .get("steps")
            .and_then(Value::as_array)
            .is_some_and(|steps| {
                steps.iter().any(|s| {
                    s.get("uses")
                        .and_then(Value::as_str)
                        .is_some_and(|u| u.starts_with("Delnegend/actions/publish-release@"))
                })
            });
        if job_id == "publish" || calls_publish {
            if job_id != "publish" {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    &format!(
                        "job '{job_id}' calls publish-release; move it into a dedicated `publish` job on `ubuntu-slim`"
                    ),
                );
            } else if job.get("runs-on").and_then(Value::as_str) != Some("ubuntu-slim") {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(path),
                    "release.yml `publish` job must run on `ubuntu-slim`",
                );
            }
        }
    }
}

/// Checks that `.github/workflows/deps.yml` matches tracked Cargo and Bun lockfiles.
fn check_deps_coherence(
    root: &Path,
    tracked: &TrackedFiles,
    deps_doc: Option<&(PathBuf, Value)>,
    reporter: &mut Reporter,
) {
    let cargo_lock = has_cargo_lock(tracked);
    let bun_dirs = bun_lockfile_dirs(root, tracked);

    let Some((deps_path, doc)) = deps_doc else {
        if cargo_lock || !bun_dirs.is_empty() {
            let expected_path = root.join(".github").join("workflows").join("deps.yml");
            reporter.error(
                WORKFLOWS_CHECK,
                Some(&expected_path),
                "repository tracks Cargo.lock or Bun lockfiles without `.github/workflows/deps.yml`",
            );
        }
        return;
    };

    let Some(jobs) = doc.get("jobs").and_then(Value::as_object) else {
        return;
    };
    let reusable_job = jobs.values().find(|job| {
        job.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with(REUSABLE_DEPS_PREFIX))
    });
    let Some(job) = reusable_job else {
        return;
    };

    let with_map = job.get("with").and_then(Value::as_object);
    let cargo_enabled = with_map
        .and_then(|m| m.get("cargo"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let bun_enabled = with_map
        .and_then(|m| m.get("bun"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if !cargo_enabled && !bun_enabled {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(deps_path),
            "deps.yml calls reusable-deps-update.yml with neither `cargo: true` nor `bun: true`; remove it or enable a toolchain",
        );
        return;
    }

    if cargo_lock && !cargo_enabled {
        reporter.error(
            WORKFLOWS_CHECK,
            Some(deps_path),
            "repository tracks Cargo.lock but deps.yml does not set `cargo: true`",
        );
    }

    if !bun_dirs.is_empty() {
        if !bun_enabled {
            reporter.error(
                WORKFLOWS_CHECK,
                Some(deps_path),
                "repository tracks Bun lockfiles but deps.yml does not set `bun: true`",
            );
            return;
        }
        let configured_dirs: BTreeSet<String> = with_map
            .and_then(|m| m.get("bun-dir"))
            .and_then(Value::as_str)
            .unwrap_or(".")
            .split_whitespace()
            .map(|d| {
                let norm = d.trim_matches('/');
                if norm.is_empty() {
                    ".".to_string()
                } else {
                    norm.to_string()
                }
            })
            .collect();
        for dir in &bun_dirs {
            if !configured_dirs.contains(dir) {
                reporter.error(
                    WORKFLOWS_CHECK,
                    Some(deps_path),
                    &format!(
                        "deps.yml `bun-dir` is missing tracked Bun lockfile directory `{dir}`"
                    ),
                );
            }
        }
    }
}
