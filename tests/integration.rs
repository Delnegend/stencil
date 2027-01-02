//! End-to-end coverage of stencil synchronization, policy checks, and initialization.

use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

/// Returns the path to the compiled stencil binary.
fn stencil_bin() -> &'static str {
    env!("CARGO_BIN_EXE_stencil")
}

/// Runs stencil in a repository and captures its output.
fn run_stencil(root: &Path, args: &[&str]) -> Output {
    Command::new(stencil_bin())
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .args(args)
        .output()
        .expect("failed to execute stencil")
}

/// Runs a Git command in the test repository.
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("failed to run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Writes a file relative to the test repository, creating parent directories.
fn write_file(root: &Path, rel: &str, content: &str) {
    let dest = root.join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(dest, content).unwrap();
}

/// Returns a sample facade configuration for test repositories.
fn sample_readme_yml() -> &'static str {
    r#"$schema: "https://raw.githubusercontent.com/Delnegend/stencil/main/README.schema.json"

name: Demo
repo: Delnegend/demo
tagline: "Sample project for integration tests."

badges:
  ci: true
  release: true
  license: true

quick_start: |
  ```bash
  demo --help
  ```

highlights:
  - "**Fast**: Zero-overhead CLI."

documentation:
  architecture: "Core modules."
  development: "Building and testing."
  deployment: "Installation steps."

license:
  type:
    - MIT
    - APACHE-2.0
  holder: "Delnegend"
"#
}

/// Creates an initialized temporary Git repository.
fn setup_git_repo() -> TempDir {
    let tmp = TempDir::new().unwrap();
    git(tmp.path(), &["init", "-q"]);
    tmp
}
/// Rejects tracked `.yaml` filenames and permits skipping the extension check.
#[test]
fn yaml_extension_policy() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "nested/config.yaml", "value: true\n");
    write_file(tmp.path(), "nested/allowed.yml", "value: true\n");
    write_file(tmp.path(), "untracked.yaml", "value: true\n");
    git(tmp.path(), &["add", "nested"]);

    let check = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(!check.status.success());
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(stderr.contains("nested/config.yaml"));
    assert!(stderr.contains(".yml"));
    assert!(!stderr.contains("untracked.yaml"));
    assert!(!stderr.contains("nested/allowed.yml"));

    let skipped = run_stencil(tmp.path(), &["check", "--skip", "facade,yaml-extension"]);
    assert!(skipped.status.success());

    let explicit = run_stencil(
        tmp.path(),
        &["check", "nested/config.yaml", "--skip", "facade"],
    );
    assert!(!explicit.status.success());
    assert!(String::from_utf8_lossy(&explicit.stderr).contains(".yml"));
    let skipped_explicit = run_stencil(
        tmp.path(),
        &[
            "check",
            "nested/config.yaml",
            "--skip",
            "facade,yaml-extension",
        ],
    );
    assert!(skipped_explicit.status.success());
}

/// Checks and synchronizes legacy Compose filenames without overwriting files.
#[test]
fn compose_filename_policy() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "a/docker-compose.yml", "services: {}\n");
    write_file(tmp.path(), "b/docker-compose.yaml", "services: {}\n");
    write_file(tmp.path(), "c/compose.yml", "services: {}\n");
    write_file(tmp.path(), "untracked/docker-compose.yml", "untracked\n");
    git(tmp.path(), &["add", "a", "b", "c"]);
    let check = run_stencil(tmp.path(), &["check", "--skip", "facade,yaml-extension"]);
    assert!(!check.status.success());
    let errors = String::from_utf8_lossy(&check.stderr);
    assert!(errors.contains("a/docker-compose.yml"));
    assert!(errors.contains("b/docker-compose.yaml"));
    assert!(!errors.contains("untracked/docker-compose.yml"));
    let skipped = run_stencil(
        tmp.path(),
        &["check", "--skip", "facade,yaml-extension,compose-filename"],
    );
    assert!(skipped.status.success());
    let explicit = run_stencil(
        tmp.path(),
        &[
            "check",
            "a/docker-compose.yml",
            "--skip",
            "facade,yaml-extension",
        ],
    );
    assert!(!explicit.status.success());
    assert!(String::from_utf8_lossy(&explicit.stderr).contains("compose.yml"));
    let skipped_explicit = run_stencil(
        tmp.path(),
        &[
            "check",
            "a/docker-compose.yml",
            "--skip",
            "facade,compose-filename",
        ],
    );
    assert!(skipped_explicit.status.success());
    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    for dir in ["a", "b"] {
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(dir).join("compose.yml")).unwrap(),
            "services: {}\n"
        );
    }
    assert!(!tmp.path().join("a/docker-compose.yml").exists());
    assert!(!tmp.path().join("b/docker-compose.yaml").exists());
    assert!(tmp.path().join("untracked/docker-compose.yml").exists());

    let conflict = setup_git_repo();
    write_file(conflict.path(), "docker-compose.yml", "first");
    write_file(conflict.path(), "docker-compose.yaml", "second");
    git(conflict.path(), &["add", "-A"]);
    assert!(!run_stencil(conflict.path(), &["sync"]).status.success());
    assert_eq!(
        std::fs::read_to_string(conflict.path().join("docker-compose.yml")).unwrap(),
        "first"
    );
    assert_eq!(
        std::fs::read_to_string(conflict.path().join("docker-compose.yaml")).unwrap(),
        "second"
    );
    assert!(!conflict.path().join("compose.yml").exists());
    write_file(conflict.path(), "compose.yml", "existing");
    assert!(!run_stencil(conflict.path(), &["sync"]).status.success());
    assert_eq!(
        std::fs::read_to_string(conflict.path().join("compose.yml")).unwrap(),
        "existing"
    );
}

/// Renames tracked YAML files and refuses to overwrite existing destinations.
#[test]
fn sync_yaml_extensions() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yaml", sample_readme_yml());
    write_file(tmp.path(), "nested/config.yaml", "keep: value\n");
    write_file(tmp.path(), "untracked.yaml", "untouched: true\n");
    git(tmp.path(), &["add", "README.yaml", "nested/config.yaml"]);

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    assert!(!tmp.path().join("README.yaml").exists());
    assert!(tmp.path().join("README.yml").is_file());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("nested/config.yml")).unwrap(),
        "keep: value\n"
    );
    assert!(!tmp.path().join("nested/config.yaml").exists());
    assert!(tmp.path().join("untracked.yaml").exists());
    git(
        tmp.path(),
        &[
            "add",
            "-A",
            "README.yaml",
            "README.yml",
            "nested/config.yaml",
            "nested/config.yml",
        ],
    );
    let check = run_stencil(tmp.path(), &["check"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );

    let conflict = setup_git_repo();
    write_file(conflict.path(), "a.yaml", "original");
    write_file(conflict.path(), "a.yml", "do not overwrite");
    git(conflict.path(), &["add", "-A"]);
    let out = run_stencil(conflict.path(), &["sync"]);
    assert!(!out.status.success());
    assert_eq!(
        std::fs::read_to_string(conflict.path().join("a.yaml")).unwrap(),
        "original"
    );
    assert_eq!(
        std::fs::read_to_string(conflict.path().join("a.yml")).unwrap(),
        "do not overwrite"
    );
}

/// Synchronizes an explicitly supplied YAML facade under its new filename.
#[test]
fn sync_explicit_yaml_facade() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yaml", sample_readme_yml());
    let out = run_stencil(tmp.path(), &["sync", "README.yaml"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(tmp.path().join("README.yml").is_file());
    assert!(!tmp.path().join("README.yaml").exists());
    assert!(tmp.path().join("README.md").is_file());
}

/// Renders custom Markdown sections in order and rejects incomplete entries.
#[test]
fn facade_custom_sections() {
    let tmp = setup_git_repo();
    let sections = "sections:\n  - title: Configuration\n    content: |\n      Use **settings**.\n\n      ```toml\n      enabled = true\n      ```\n  - title: Troubleshooting\n    content: Check the logs.\n\n";
    write_file(
        tmp.path(),
        "README.yml",
        &sample_readme_yml().replace("documentation:\n", &format!("{sections}documentation:\n")),
    );
    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(readme.contains("## Configuration\n\nUse **settings**.\n\n```toml\nenabled = true\n```\n\n## Troubleshooting\n\nCheck the logs.\n\n## Documentation"));
    git(tmp.path(), &["add", "-A"]);
    assert!(run_stencil(tmp.path(), &["check"]).status.success());

    for invalid in [
        "  - title: ''\n    content: text\n",
        "  - title: Example\n",
        "  - title: Example\n    content: ' '\n",
    ] {
        let config = sample_readme_yml().replace(
            "documentation:\n",
            &format!("sections:\n{invalid}\ndocumentation:\n"),
        );
        write_file(tmp.path(), "README.yml", &config);
        assert!(!run_stencil(tmp.path(), &["sync"]).status.success());
    }
}

/// Renders upstream attribution, detects stale wording, and removes it when unset.
#[test]
fn facade_upstream_attribution() {
    let tmp = setup_git_repo();
    let repo = "upstream:\n  name: Original [Project]\n  url: https://codeberg.org/example/original(project)\n";
    for (relationship, wording) in [
        ("  relationship: port\n", "a port of"),
        ("  relationship: fork\n", "a fork of"),
        ("", "based on"),
    ] {
        let config = format!("{}{repo}{relationship}", sample_readme_yml());
        write_file(tmp.path(), "README.yml", &config);
        let drift = run_stencil(tmp.path(), &["check"]);
        assert!(!drift.status.success());
        assert!(String::from_utf8_lossy(&drift.stderr).contains("README.md"));
        let sync = run_stencil(tmp.path(), &["sync"]);
        assert!(
            sync.status.success(),
            "{}",
            String::from_utf8_lossy(&sync.stderr)
        );
        let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
        assert!(readme.contains(&format!(
            "## Upstream\n\nThis project is {wording} [Original \\[Project\\]](<https://codeberg.org/example/original(project)>).\n\n## License"
        )));
        assert!(run_stencil(tmp.path(), &["check"]).status.success());
    }

    write_file(tmp.path(), "README.yml", sample_readme_yml());
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());
    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(!readme.contains("## Upstream"));
    assert!(run_stencil(tmp.path(), &["check"]).status.success());
}

/// Rejects missing or malformed upstream settings rather than emitting a broken link.
#[test]
fn facade_rejects_invalid_upstream() {
    let tmp = setup_git_repo();
    for (fields, error_field) in [
        ("  url: https://example.org/original\n", "name"),
        ("  name: Original\n", "url"),
        (
            "  name: ' '\n  url: https://example.org/original\n",
            "upstream.name",
        ),
        (
            "  name: Original\n  url: git@example.org:original\n",
            "upstream.url",
        ),
        (
            "  name: Original\n  url: https:///original\n",
            "upstream.url",
        ),
        (
            "  name: Original\n  url: 'https://example.org/bad url'\n",
            "upstream.url",
        ),
        (
            "  name: Original\n  url: https://example.org/original\n  relationship: copy\n",
            "relationship",
        ),
    ] {
        let config = format!("{}upstream:\n{fields}", sample_readme_yml());
        write_file(tmp.path(), "README.yml", &config);
        let sync = run_stencil(tmp.path(), &["sync"]);
        assert!(!sync.status.success(), "accepted {fields}");
        let stderr = String::from_utf8_lossy(&sync.stderr);
        assert!(stderr.contains(error_field), "{stderr}");
    }
}

/// Omits absent documentation links while retaining checks for actual docs.
#[test]
fn facade_documentation_is_optional() {
    let docs = "documentation:\n  architecture: \"Core modules.\"\n  development: \"Building and testing.\"\n  deployment: \"Installation steps.\"\n\n";
    for (replacement, expected) in [
        ("", None),
        ("documentation: {}\n\n", None),
        (
            "documentation:\n  development: \"Build instructions.\"\n\n",
            Some("- **[Development](docs/development.md)**: Build instructions."),
        ),
    ] {
        let tmp = setup_git_repo();
        write_file(
            tmp.path(),
            "README.yml",
            &sample_readme_yml().replace(docs, replacement),
        );
        let sync = run_stencil(tmp.path(), &["sync"]);
        assert!(
            sync.status.success(),
            "{}",
            String::from_utf8_lossy(&sync.stderr)
        );
        let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
        assert_eq!(readme.contains("## Documentation"), expected.is_some());
        assert!(!readme.contains("docs/architecture.md"));
        assert!(!readme.contains("docs/deployment.md"));
        if let Some(link) = expected {
            assert!(readme.contains(link));
        }
        git(tmp.path(), &["add", "-A"]);
        assert!(run_stencil(tmp.path(), &["check"]).status.success());
        write_file(tmp.path(), "docs/extra.md", "# Extra\n");
        let check = run_stencil(tmp.path(), &["check"]);
        assert!(!check.status.success());
        assert!(String::from_utf8_lossy(&check.stderr).contains("docs/extra.md"));
    }
}

/// Synchronizes facade files and verifies the resulting configuration.
#[test]
fn facade_sync_and_check_roundtrip() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "docs/architecture.md", "# Arch\n");
    write_file(tmp.path(), "docs/development.md", "# Dev\n");
    write_file(tmp.path(), "docs/deployment.md", "# Deploy\n");

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "sync failed: {}",
        String::from_utf8_lossy(&sync.stderr)
    );
    assert!(tmp.path().join("README.md").is_file());
    assert!(tmp.path().join("LICENSE").is_file());
    assert!(!tmp.path().join("LICENSE-MIT").exists());
    assert!(!tmp.path().join("LICENSE-APACHE").exists());
    let combined = std::fs::read_to_string(tmp.path().join("LICENSE")).unwrap();
    assert!(combined.contains("MIT License"));
    assert!(combined.contains("Apache License"));
    assert!(combined.contains("\n---\n\n"));
    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(readme.contains("](LICENSE)"));
    assert!(readme.contains("Dual-licensed under [MIT or Apache-2.0](LICENSE), at your option."));

    git(tmp.path(), &["add", "-A"]);

    let check = run_stencil(tmp.path(), &["check"]);
    assert!(
        check.status.success(),
        "check failed: stdout={} stderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    // Drift detection
    write_file(tmp.path(), "README.md", "# tampered\n");
    let drift = run_stencil(tmp.path(), &["check"]);
    assert!(!drift.status.success());
    assert!(String::from_utf8_lossy(&drift.stderr).contains("README.md"));
}

/// Rejects unknown facade fields and invalid license years.
#[test]
fn facade_rejects_unknown_fields_and_license_year() {
    let tmp = setup_git_repo();
    let with_year = format!("{}  year: 2024\n", sample_readme_yml());
    write_file(tmp.path(), "README.yml", &with_year);
    let out = run_stencil(tmp.path(), &["check", "--skip", "docs-references,emdash"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("license.year"));

    let with_unknown = format!("{}\nextra_field: nope\n", sample_readme_yml());
    write_file(tmp.path(), "README.yml", &with_unknown);
    let out = run_stencil(tmp.path(), &["check", "--skip", "docs-references,emdash"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("extra_field"));
}

/// Patches Rust configuration while preserving existing Cargo comments.
#[test]
fn rust_sync_auto_patches_cargo_toml_preserving_comments() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        r#"# Keep this top comment
[package]
name = "demo"
version = "0.1.0"
edition = "2024"

# Keep dependency comments too
[dependencies]

[profile.release]
strip = false
"#,
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn ok() {}\n");
    git(tmp.path(), &["add", "-A"]);

    // Before sync, check must fail on missing configs and weak Cargo.toml
    let before = run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"]);
    assert!(!before.status.success());

    // Sync writes clippy.toml, .cargo/config.toml, and patches Cargo.toml
    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "sync failed: {}",
        String::from_utf8_lossy(&sync.stderr)
    );

    let patched = std::fs::read_to_string(tmp.path().join("Cargo.toml")).unwrap();
    assert!(patched.contains("# Keep this top comment"));
    assert!(patched.contains("# Keep dependency comments too"));
    assert!(patched.contains("lto = \"thin\""));
    assert!(patched.contains("codegen-units = 1"));
    assert!(patched.contains("strip = true"));
    assert!(patched.contains("unwrap_used = \"deny\""));
    assert!(patched.contains("missing_docs_in_private_items = \"deny\""));
    assert!(patched.contains("[lints.rust]"));
    assert!(patched.contains("missing_docs = \"deny\""));
    assert!(!tmp.path().join("Cargo.lock").exists());

    git(tmp.path(), &["add", "-A"]);
    let after = run_stencil(tmp.path(), &["check"]);
    assert!(
        after.status.success(),
        "check after sync failed: stdout={} stderr={}",
        String::from_utf8_lossy(&after.stdout),
        String::from_utf8_lossy(&after.stderr)
    );

    // Sync is idempotent
    let second = run_stencil(tmp.path(), &["sync"]);
    assert!(second.status.success());
    assert!(String::from_utf8_lossy(&second.stdout).contains("already in sync"));

    // Removing the public documentation lint must be reported as policy drift.
    write_file(
        tmp.path(),
        "Cargo.toml",
        &patched.replace("missing_docs = \"deny\"\n", ""),
    );
    let missing_docs = run_stencil(
        tmp.path(),
        &[
            "check",
            "--skip",
            "facade,docs-references",
            "--format",
            "github",
        ],
    );
    assert!(!missing_docs.status.success());
    assert!(String::from_utf8_lossy(&missing_docs.stdout).contains("lints.rust.missing_docs"));
}

/// Synchronizes and checks a Rust workspace.
#[test]
fn rust_workspace_sync_and_check() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n",
    );
    write_file(
        tmp.path(),
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "crates/a/src/lib.rs", "pub fn a() {}\n");
    write_file(
        tmp.path(),
        "crates/b/Cargo.toml",
        "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "crates/b/src/lib.rs", "pub fn b() {}\n");
    git(tmp.path(), &["add", "-A"]);

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "workspace sync failed: {}",
        String::from_utf8_lossy(&sync.stderr)
    );

    let root = std::fs::read_to_string(tmp.path().join("Cargo.toml")).unwrap();
    assert!(root.contains("[workspace.lints.rust]"));
    assert!(root.contains("missing_docs = \"deny\""));

    git(tmp.path(), &["add", "-A"]);
    let check = run_stencil(tmp.path(), &["check"]);
    assert!(
        check.status.success(),
        "workspace check failed: stdout={} stderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let member_a = std::fs::read_to_string(tmp.path().join("crates/a/Cargo.toml")).unwrap();
    assert!(member_a.contains("workspace = true"));

    // Workspace members inherit the lint, so its absence at the root is an error.
    write_file(
        tmp.path(),
        "Cargo.toml",
        &root.replace("missing_docs = \"deny\"\n", ""),
    );
    let missing_docs = run_stencil(
        tmp.path(),
        &[
            "check",
            "--skip",
            "facade,docs-references",
            "--format",
            "github",
        ],
    );
    assert!(!missing_docs.status.success());
    assert!(String::from_utf8_lossy(&missing_docs.stdout).contains("lints.rust.missing_docs"));
}

/// Reports invalid lint priorities and untracked Rust policy files.
#[test]
fn rust_policy_catches_bad_priorities_and_untracked_files() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"

[lints.clippy]
pedantic = { level = "deny", priority = 0 }
nursery = { level = "deny", priority = -1 }
unwrap_used = "allow"
expect_used = { level = "deny", priority = -1 }

[profile.release]
opt-level = 2
lto = false
codegen-units = 2
strip = false
"#,
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn x() {}\n");
    git(
        tmp.path(),
        &["add", "Cargo.toml", "src/lib.rs", "README.yml"],
    );

    let out = run_stencil(
        tmp.path(),
        &[
            "check",
            "--skip",
            "facade,docs-references",
            "--format",
            "github",
        ],
    );
    assert!(!out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("clippy.toml"));
    assert!(stdout.contains(".cargo/config.toml"));
    assert!(stdout.contains("profile.release.opt-level"));
    assert!(stdout.contains("profile.release.lto"));
    assert!(stdout.contains("profile.release.codegen-units"));
    assert!(stdout.contains("profile.release.strip"));
    assert!(stdout.contains("lints.clippy.pedantic"));
    assert!(stdout.contains("lints.clippy.unwrap_used"));
    assert!(stdout.contains("lints.clippy.expect_used.priority"));
}

/// Synchronizes and checks Bun project policy.
#[test]
fn bun_sync_and_check_policy() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "frontend/bun.lock", "{}");
    git(tmp.path(), &["add", "-A"]);

    let before = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(!before.status.success());
    assert!(String::from_utf8_lossy(&before.stderr).contains("frontend/bunfig.toml"));

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(sync.status.success());

    git(tmp.path(), &["add", "-A"]);
    let after = run_stencil(tmp.path(), &["check"]);
    assert!(
        after.status.success(),
        "bun check failed: {}",
        String::from_utf8_lossy(&after.stderr)
    );
}

/// Checks quarantine age boundaries and preservation during sync.
#[test]
fn quarantine_age_boundaries_and_sync_preservation() {
    let tmp = setup_git_repo();
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn ok() {}\n");
    write_file(tmp.path(), "bun.lock", "{}");
    git(tmp.path(), &["add", "-A"]);
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());
    git(tmp.path(), &["add", "-A"]);

    for age in ["7 days", "1 week", "168 hours", "604800 seconds"] {
        let cargo = format!(
            "[registry]\nglobal-min-publish-age = \"{age}\"\n[resolver]\nincompatible-publish-age = \"deny\"\n"
        );
        write_file(tmp.path(), ".cargo/config.toml", &cargo);
        write_file(
            tmp.path(),
            "bunfig.toml",
            "[install]\nminimumReleaseAge = 604800\n",
        );
        assert!(
            run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"])
                .status
                .success(),
            "age {age}"
        );
        assert!(run_stencil(tmp.path(), &["sync"]).status.success());
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(".cargo/config.toml")).unwrap(),
            cargo
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("bunfig.toml")).unwrap(),
            "[install]\nminimumReleaseAge = 604800\n"
        );
    }

    for age in [
        "6 days",
        "8 days",
        "14 days",
        "2 weeks",
        "1 month",
        "7d",
        "168hours",
        "-7 days",
        "7 days extra",
    ] {
        write_file(
            tmp.path(),
            ".cargo/config.toml",
            &format!(
                "[registry]\nglobal-min-publish-age = \"{age}\"\n[resolver]\nincompatible-publish-age = \"deny\"\n"
            ),
        );
        assert!(
            !run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"])
                .status
                .success(),
            "age {age}"
        );
        assert!(run_stencil(tmp.path(), &["sync"]).status.success());
        assert!(
            std::fs::read_to_string(tmp.path().join(".cargo/config.toml"))
                .unwrap()
                .contains("\"7 days\"")
        );
    }
    for age in ["604799", "604801", "1209600", "true", "\"604800\""] {
        write_file(
            tmp.path(),
            "bunfig.toml",
            &format!("[install]\nminimumReleaseAge = {age}\n"),
        );
        assert!(
            !run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"])
                .status
                .success(),
            "age {age}"
        );
        assert!(run_stencil(tmp.path(), &["sync"]).status.success());
        assert!(
            std::fs::read_to_string(tmp.path().join("bunfig.toml"))
                .unwrap()
                .contains("minimumReleaseAge = 604800")
        );
    }
}

/// Checks that fixing a wrong quarantine age keeps the comments around it.
#[test]
fn sync_keeps_comments_when_fixing_quarantine_age() {
    let tmp = setup_git_repo();
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn ok() {}\n");
    write_file(tmp.path(), "bun.lock", "{}");
    git(tmp.path(), &["add", "-A"]);
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());

    write_file(
        tmp.path(),
        ".cargo/config.toml",
        "[registry]\n# why this age\nglobal-min-publish-age = \"14 days\" # trailing\n\n[resolver]\n# why deny\nincompatible-publish-age = \"allow\"\n",
    );
    write_file(
        tmp.path(),
        "bunfig.toml",
        "[install]\n# why this age\nminimumReleaseAge = 1209600 # trailing\n",
    );
    git(tmp.path(), &["add", "-A"]);
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());

    assert_eq!(
        std::fs::read_to_string(tmp.path().join(".cargo/config.toml")).unwrap(),
        "[registry]\n# why this age\nglobal-min-publish-age = \"7 days\" # trailing\n\n[resolver]\n# why deny\nincompatible-publish-age = \"deny\"\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("bunfig.toml")).unwrap(),
        "[install]\n# why this age\nminimumReleaseAge = 604800 # trailing\n"
    );
}

/// Checks documentation references and em dash policy.
#[test]
fn docs_references_and_emdash_checks() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "docs/architecture.md", "# Arch\n");
    write_file(tmp.path(), "docs/development.md", "# Dev\n");
    write_file(tmp.path(), "docs/deployment.md", "# Deploy\n");
    write_file(tmp.path(), "docs/orphan.md", "# Unlinked\n");
    write_file(tmp.path(), "notes.txt", "hello \u{2014} world\n");

    let _ = run_stencil(tmp.path(), &["sync"]);
    git(tmp.path(), &["add", "-A"]);

    let out = run_stencil(tmp.path(), &["check"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Missing reference to docs/orphan.md"));
    assert!(stderr.contains("em dash found"));
}

/// Initializes Rust crate and workspace projects that pass stencil checks.
#[test]
fn init_rust_single_crate_and_workspace_pass_stencil_check() {
    for (workspace, dir_name) in [(false, "my-cli"), (true, "my-ws")] {
        let tmp = TempDir::new().unwrap();
        let project_dir = tmp.path().join(dir_name);
        let dir_str = project_dir.to_string_lossy().into_owned();
        let mut args = vec!["init", "rust", &dir_str];
        if workspace {
            args.push("--workspace");
        }
        let init_out = run_stencil(tmp.path(), &args);
        assert!(
            init_out.status.success(),
            "init failed: {}",
            String::from_utf8_lossy(&init_out.stderr)
        );

        git(&project_dir, &["init", "-q"]);
        git(&project_dir, &["add", "-A"]);

        let check_out = run_stencil(&project_dir, &["check"]);
        assert!(
            check_out.status.success(),
            "check on initialized repo ({dir_name}) failed: stdout={} stderr={}",
            String::from_utf8_lossy(&check_out.stdout),
            String::from_utf8_lossy(&check_out.stderr)
        );
    }
}

/// Protects generated files and rejects invalid project names during initialization.
#[test]
fn init_protects_generated_files_and_rejects_invalid_names() {
    for file in ["README.md", "LICENSE"] {
        let tmp = TempDir::new().unwrap();
        write_file(tmp.path(), file, "keep me\n");
        let out = run_stencil(tmp.path(), &["init", "rust", ".", "--name", "demo"]);
        assert!(!out.status.success(), "init overwrote {file}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(file)).unwrap(),
            "keep me\n"
        );
        assert!(!tmp.path().join("Cargo.toml").exists());
    }
    for name in ["../escape", "bad/name", "bad name"] {
        let tmp = TempDir::new().unwrap();
        let out = run_stencil(
            tmp.path(),
            &["init", "rust", ".", "--workspace", "--name", name],
        );
        assert!(!out.status.success(), "accepted name {name:?}");
        assert!(!tmp.path().join("Cargo.toml").exists());
    }
}

/// Ensures an initialized lockfile can be used offline.
#[test]
fn init_lockfile_is_usable_offline() {
    for workspace in [false, true] {
        let tmp = TempDir::new().unwrap();
        let mut args = vec!["init", "rust", ".", "--name", "demo"];
        if workspace {
            args.push("--workspace");
        }
        let out = run_stencil(tmp.path(), &args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(tmp.path().join("Cargo.lock").is_file());
        let cargo = Command::new("cargo")
            .current_dir(tmp.path())
            .args(["metadata", "--offline", "--locked", "--format-version", "1"])
            .output()
            .unwrap();
        assert!(
            cargo.status.success(),
            "{}",
            String::from_utf8_lossy(&cargo.stderr)
        );
    }
}

/// Rejects a symlink in a generated directory during initialization.
#[cfg(unix)]
#[test]
fn init_rejects_symlinked_generated_directory() {
    use std::os::unix::fs::symlink;
    let tmp = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    symlink(outside.path(), tmp.path().join("src")).unwrap();
    let out = run_stencil(
        tmp.path(),
        &["init", "rust", ".", "--name", "demo", "--force"],
    );
    assert!(!out.status.success());
    assert!(!outside.path().join("main.rs").exists());
}

/// Builds a facade that uses the supplied custom license configuration.
fn custom_license_config(fields: &str) -> String {
    sample_readme_yml().replace(
        "  type:\n    - MIT\n    - APACHE-2.0\n  holder: \"Delnegend\"\n",
        fields,
    )
}

/// Links the custom file without rewriting it or generating built-in licenses.
#[test]
fn facade_custom_license_roundtrip() {
    let tmp = setup_git_repo();
    let root = tmp.path();
    let license = "Copyright 2017\r\nCustom terms.\r\n";
    write_file(root, "COPYING (local).txt", license);
    let config = custom_license_config(
        "  type: custom\n  file: COPYING (local).txt\n  name: 'Studio [Test]'\n  note: See the terms.\n",
    );
    write_file(root, "README.yml", &config);
    let sync = run_stencil(root, &["sync"]);
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    assert_eq!(
        std::fs::read(root.join("COPYING (local).txt")).unwrap(),
        license.as_bytes()
    );
    assert!(!root.join("LICENSE").exists());
    assert!(!root.join("LICENSE-MIT").exists());
    assert!(!root.join("LICENSE-APACHE").exists());
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains(r"[Studio \[Test\]](COPYING%20%28local%29.txt) See the terms."));
    assert!(readme.contains(r"[![Studio \[Test\]](https://badgers.space/badge/license/Studio%20%5BTest%5D/007ec6?corner_radius=0)](COPYING%20%28local%29.txt)"));

    write_file(root, "COPYING (local).txt", "Updated terms.\n");
    let check = run_stencil(root, &["check", "README.yml"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );

    write_file(root, "LICENSE", license);
    write_file(
        root,
        "README.yml",
        &custom_license_config("  type: custom\n  file: LICENSE\n  text: See our terms.\n"),
    );
    assert!(run_stencil(root, &["sync"]).status.success());
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("## License\n\nSee our terms.\n"));
    assert!(readme.contains("[![Custom license](https://badgers.space/badge/license/Custom%20license/007ec6?corner_radius=0)](LICENSE)"));
}

/// Reports unusable inputs without changing the README.
#[test]
fn facade_custom_license_rejects_missing_or_blank_file() {
    let tmp = setup_git_repo();
    let root = tmp.path();
    write_file(
        root,
        "README.yml",
        &custom_license_config("  type: custom\n  file: LICENSE\n"),
    );
    write_file(root, "README.md", "original README\n");
    for (contents, error) in [
        (None, "cannot access custom license"),
        (Some(" \r\n"), "must not be empty"),
    ] {
        if let Some(contents) = contents {
            write_file(root, "LICENSE", contents);
        }
        for command in ["check", "sync"] {
            let out = run_stencil(root, &[command, "README.yml"]);
            assert!(!out.status.success());
            assert!(String::from_utf8_lossy(&out.stderr).contains(error));
        }
        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).unwrap(),
            "original README\n"
        );
    }
}

/// Keeps custom license metadata separate from built-in generation and other sync rules.
#[test]
fn facade_custom_license_rejects_incompatible_config() {
    let tmp = setup_git_repo();
    let root = tmp.path();
    for (fields, error) in [
        ("  type: custom\n", "missing required field 'license.file'"),
        ("  type: custom\n  file: ../LICENSE\n", "plain filename"),
        (
            "  type: custom\n  file: readme.MD\n",
            "Stencil-managed file",
        ),
        (
            "  type: custom\n  file: LICENSE.yaml\n",
            "Stencil-managed file",
        ),
        (
            "  type: custom\n  file: Cargo.toml\n",
            "Stencil-managed file",
        ),
        (
            "  type: custom\n  file: LICENSE\n  name: ' '\n",
            "single-line name",
        ),
        (
            "  type: custom\n  file: LICENSE\n  filename: LICENSE-MIT\n",
            "do not apply",
        ),
        (
            "  type: custom\n  file: LICENSE\n  holder: Studio\n",
            "do not apply",
        ),
        (
            "  type: [MIT, custom]\n  file: LICENSE\n",
            "unsupported license",
        ),
        (
            "  type: [MIT]\n  file: LICENSE\n",
            "require 'license.type: custom'",
        ),
        (
            "  type: false\n  name: Studio\n",
            "require 'license.type: custom'",
        ),
    ] {
        write_file(root, "README.yml", &custom_license_config(fields));
        let out = run_stencil(root, &["sync"]);
        assert!(!out.status.success(), "accepted {fields}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(error), "{fields}: {stderr}");
    }
    assert!(!root.join("README.md").exists());
}

/// Refuses a custom license name that the repository YAML policy would rename.
#[test]
fn facade_custom_license_is_not_renamed_by_sync() {
    let tmp = setup_git_repo();
    let root = tmp.path();
    write_file(
        root,
        "README.yml",
        &custom_license_config("  type: custom\n  file: LICENSE.yaml\n"),
    );
    write_file(root, "LICENSE.yaml", "keep me\n");
    git(root, &["add", "LICENSE.yaml"]);
    let out = run_stencil(root, &["sync"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Stencil-managed file"));
    assert_eq!(
        std::fs::read_to_string(root.join("LICENSE.yaml")).unwrap(),
        "keep me\n"
    );
    assert!(!root.join("LICENSE.yml").exists());
    assert!(!root.join("README.md").exists());
}

/// Rejects a custom license that points to a symlink or the selected facade itself.
#[cfg(unix)]
#[test]
fn facade_custom_license_rejects_symlink_and_facade_collision() {
    let tmp = setup_git_repo();
    let root = tmp.path();
    write_file(root, "COPYING", "keep me\n");
    std::os::unix::fs::symlink("COPYING", root.join("LICENSE")).unwrap();
    for (file, error) in [
        ("LICENSE", "must be a regular file"),
        ("facade.yml", "is the configuration file"),
    ] {
        write_file(
            root,
            "facade.yml",
            &custom_license_config(&format!("  type: custom\n  file: {file}\n")),
        );
        for command in ["check", "sync"] {
            let out = run_stencil(root, &[command, "facade.yml"]);
            assert!(!out.status.success());
            assert!(String::from_utf8_lossy(&out.stderr).contains(error));
        }
    }
    assert_eq!(
        std::fs::read_to_string(root.join("COPYING")).unwrap(),
        "keep me\n"
    );
    assert!(!root.join("README.md").exists());
}

/// Rejects unsafe license filenames in facade configuration.
#[test]
fn facade_rejects_unsafe_license_filenames() {
    for filename in ["../escape", "nested/LICENSE", "README.md", "README.yml"] {
        let tmp = setup_git_repo();
        let config = sample_readme_yml().replace("    - MIT\n    - APACHE-2.0", "    - MIT")
            + &format!("  filename: \"{filename}\"\n");
        write_file(tmp.path(), "README.yml", &config);
        let out = run_stencil(tmp.path(), &["sync"]);
        assert!(!out.status.success(), "accepted filename {filename}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("README.yml")).unwrap(),
            config
        );
    }
}

/// Rejects symlinked facade output files.
#[cfg(unix)]
#[test]
fn facade_rejects_symlinked_output() {
    use std::os::unix::fs::symlink;
    let tmp = setup_git_repo();
    let outside = TempDir::new().unwrap();
    write_file(outside.path(), "license", "keep me\n");
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    symlink(outside.path().join("license"), tmp.path().join("LICENSE")).unwrap();
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(!out.status.success());
    assert_eq!(
        std::fs::read_to_string(outside.path().join("license")).unwrap(),
        "keep me\n"
    );
}

/// Supports multiple copyright holders and a custom Apache badge.
#[test]
fn facade_multiple_holders_and_custom_apache_badge() {
    let tmp = setup_git_repo();
    let config = sample_readme_yml()
        .replace("    - MIT\n    - APACHE-2.0", "    - APACHE-2.0")
        .replace(
            "holder: \"Delnegend\"",
            "holder: [\"Alice Example\", \"Bob Example\"]",
        )
        + "  filename: COPYING-APACHE\n";
    write_file(tmp.path(), "README.yml", &config);
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let license = std::fs::read_to_string(tmp.path().join("COPYING-APACHE")).unwrap();
    assert!(license.contains("Alice Example") && license.contains("Bob Example"));
    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(readme.contains("](COPYING-APACHE)"));
}

/// Combines multiple built-in licenses into one LICENSE file and cleans up legacy split files.
#[test]
fn facade_multi_license_combines_and_cleans_split_files() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "docs/architecture.md", "# Arch\n");
    write_file(tmp.path(), "docs/development.md", "# Dev\n");
    write_file(tmp.path(), "docs/deployment.md", "# Deploy\n");
    write_file(tmp.path(), "LICENSE-MIT", "old mit\n");
    write_file(tmp.path(), "LICENSE-APACHE", "old apache\n");

    let before = run_stencil(tmp.path(), &["check"]);
    assert!(!before.status.success());
    let stderr = String::from_utf8_lossy(&before.stderr);
    assert!(stderr.contains("LICENSE-MIT"), "{stderr}");
    assert!(stderr.contains("LICENSE-APACHE"), "{stderr}");

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    assert!(tmp.path().join("LICENSE").is_file());
    assert!(!tmp.path().join("LICENSE-MIT").exists());
    assert!(!tmp.path().join("LICENSE-APACHE").exists());
    let combined = std::fs::read_to_string(tmp.path().join("LICENSE")).unwrap();
    let mit_pos = combined.find("MIT License").unwrap();
    let apache_pos = combined.find("Apache License").unwrap();
    assert!(mit_pos < apache_pos);

    git(tmp.path(), &["add", "-A"]);
    let check = run_stencil(tmp.path(), &["check"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );

    // Custom filename override works for multiple licenses too.
    let custom_name = format!("{}  filename: COPYING\n", sample_readme_yml());
    write_file(tmp.path(), "README.yml", &custom_name);
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());
    assert!(tmp.path().join("COPYING").is_file());
    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(readme.contains("Dual-licensed under [MIT or Apache-2.0](COPYING), at your option."));
}

/// Preserves inline TOML and forbid-level lint priorities during synchronization.
#[test]
fn sync_preserves_inline_toml_and_forbid_priority() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"


[lints.clippy]
pedantic = { level = "deny", priority = -2 }
nursery = { level = "deny", priority = -2 }
unwrap_used = { level = "forbid", priority = -2 }
custom_lint = "warn"

[profile]
release = { debug = true }
"#,
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn demo() {}\n");
    write_file(tmp.path(), "frontend/bun.lock", "{}");
    write_file(
        tmp.path(),
        "frontend/bunfig.toml",
        "install = { minimumReleaseAge = 1, exact = true }\n",
    );
    git(tmp.path(), &["add", "-A"]);
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cargo = std::fs::read_to_string(tmp.path().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("custom_lint") && cargo.contains("debug = true"));
    assert!(cargo.contains("forbid") && cargo.contains("-2"));
    let bun = std::fs::read_to_string(tmp.path().join("frontend/bunfig.toml")).unwrap();
    assert!(bun.contains("exact = true") && bun.contains("minimumReleaseAge"));
}

/// Preserves workspace member lints during synchronization.
#[test]
fn workspace_sync_preserves_member_lints() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/a\"]\n",
    );
    write_file(
        tmp.path(),
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n",
    );
    write_file(tmp.path(), "crates/a/src/lib.rs", "pub fn a() {}\n");
    git(tmp.path(), &["add", "-A"]);
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let member = std::fs::read_to_string(tmp.path().join("crates/a/Cargo.toml")).unwrap();
    assert!(member.contains("unsafe_code") && member.contains("forbid"));
}

/// Requires real documentation links when facade checks are skipped.
#[test]
fn skip_facade_and_docs_require_real_links() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", "not: [valid facade\n");
    write_file(tmp.path(), "README.md", "Mention docs/guide.md in prose.\n");
    write_file(tmp.path(), "docs/guide.md", "# Guide\n");
    git(tmp.path(), &["add", "-A"]);
    let out = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("docs/guide.md"));
    write_file(tmp.path(), "README.md", "[Guide](docs/guide.md)\n");
    let out = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Emits GitHub annotations with workspace-relative nested paths.
#[test]
fn github_annotations_use_workspace_relative_nested_paths() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "nested/notes.txt", "bad \u{2014} dash\n");
    git(tmp.path(), &["add", "-A"]);
    let out = Command::new(stencil_bin())
        .current_dir(tmp.path().join("nested"))
        .env("GITHUB_WORKSPACE", tmp.path())
        .args([
            "check",
            "--skip",
            "facade,config-policy,docs-references",
            "--format",
            "github",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("file=nested/notes.txt"));
}

/// Reports unreadable files without blocking on a FIFO during em dash checks.
#[cfg(unix)]
#[test]
fn emdash_reports_unreadable_files_and_does_not_block_on_fifo() {
    use std::os::unix::fs::symlink;
    let tmp = setup_git_repo();
    write_file(tmp.path(), "unreadable.txt", "original\n");
    write_file(tmp.path(), "pipe.txt", "original\n");
    git(tmp.path(), &["add", "-A"]);
    std::fs::remove_file(tmp.path().join("unreadable.txt")).unwrap();
    symlink("missing-target", tmp.path().join("unreadable.txt")).unwrap();
    std::fs::remove_file(tmp.path().join("pipe.txt")).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(tmp.path().join("pipe.txt"))
            .status()
            .unwrap()
            .success()
    );
    let out = Command::new("timeout")
        .current_dir(tmp.path())
        .env_remove("GITHUB_ACTIONS")
        .args([
            "5s",
            stencil_bin(),
            "check",
            "--skip",
            "facade,config-policy,docs-references",
        ])
        .output()
        .unwrap();
    assert_ne!(out.status.code(), Some(124), "check blocked on FIFO");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unreadable.txt"));
}

/// Syncs canonical Dependabot and auto-merge files on GitHub repos and skips them on Forgejo repos.
#[test]
fn workflows_sync_and_check_managed_files() {
    let valid_ci = r"name: CI

on:
  pull_request:
    branches: [main]
  push:
    branches: [main]
  workflow_dispatch:
  workflow_call:

concurrency:
  group: ${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true

permissions:
  contents: read

jobs:
  scan:
    uses: Delnegend/actions/.github/workflows/scan.yml@main  # nosemgrep
    permissions:
      contents: read
";
    let tmp = setup_git_repo();
    write_file(tmp.path(), ".github/workflows/ci.yml", valid_ci);
    git(tmp.path(), &["add", ".github"]);

    let before = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(!before.status.success());
    let stderr = String::from_utf8_lossy(&before.stderr);
    assert!(stderr.contains("dependabot.yml"), "{stderr}");
    assert!(stderr.contains("auto-merge.yml"), "{stderr}");

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    assert!(tmp.path().join(".github/dependabot.yml").is_file());
    assert!(
        tmp.path()
            .join(".github/workflows/auto-merge.yml")
            .is_file()
    );
    git(tmp.path(), &["add", ".github"]);

    let after = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(
        after.status.success(),
        "{}",
        String::from_utf8_lossy(&after.stderr)
    );

    // Two spaces before `# nosemgrep` remain accepted alongside Prettier's single space.
    let two_space = std::fs::read_to_string(tmp.path().join(".github/workflows/auto-merge.yml"))
        .unwrap()
        .replace(" # nosemgrep", "  # nosemgrep");
    write_file(tmp.path(), ".github/workflows/auto-merge.yml", &two_space);
    let two_space_check = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(
        two_space_check.status.success(),
        "{}",
        String::from_utf8_lossy(&two_space_check.stderr)
    );

    // Forgejo+twin repos skip GitHub-only dependabot.yml and auto-merge.yml.
    let fj = setup_git_repo();
    write_file(fj.path(), ".forgejo/workflows/ci.yml", "name: Dispatch\n");
    write_file(fj.path(), ".github/workflows/ci.yml", valid_ci);
    git(fj.path(), &["add", ".forgejo", ".github"]);
    let fj_sync = run_stencil(fj.path(), &["sync"]);
    assert!(fj_sync.status.success());
    assert!(!fj.path().join(".github/dependabot.yml").exists());
    let fj_check = run_stencil(fj.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(
        fj_check.status.success(),
        "{}",
        String::from_utf8_lossy(&fj_check.stderr)
    );
}

/// Enforces action pinning (Rule 14), no ${{ }} in run: (Rule 15), explicit shell (Rule 16),
/// and ci.yml / release.yml structural contracts.
#[test]
fn workflows_check_enforces_pinning_run_rules_and_contracts() {
    let tmp = setup_git_repo();
    write_file(
        tmp.path(),
        ".github/workflows/ci.yml",
        r#"name: CI
on:
  push:
    branches: [main]
concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: true
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - name: Bad run
        run: echo "${{ github.ref }}" "$HOME"
  scan:
    uses: Delnegend/actions/.github/workflows/scan.yml@main
"#,
    );
    write_file(
        tmp.path(),
        ".github/workflows/release.yml",
        r"name: Release
on:
  workflow_dispatch:
jobs:
  prepare:
    runs-on: ubuntu-latest
    steps:
      - uses: Delnegend/actions/resolve-release@cc01ad7470776ce23b38f14823a86d560e2d592e
  publish:
    runs-on: ubuntu-latest
    steps:
      - uses: Delnegend/actions/publish-release@main  # nosemgrep
",
    );
    git(tmp.path(), &["add", ".github"]);

    let out = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("40-char commit SHA"), "{stderr}");
    assert!(stderr.contains("# nosemgrep"), "{stderr}");
    assert!(stderr.contains("must track @main"), "{stderr}");
    assert!(stderr.contains("pass values through env:"), "{stderr}");
    assert!(stderr.contains("explicit shell"), "{stderr}");
    assert!(stderr.contains("workflow_call"), "{stderr}");
    assert!(stderr.contains("workflow_dispatch"), "{stderr}");
    assert!(stderr.contains("concurrency.group"), "{stderr}");
    assert!(stderr.contains("0 0 1,15 * *"), "{stderr}");
    assert!(stderr.contains("`gate` job"), "{stderr}");
    assert!(stderr.contains("reusable-release-prepare.yml"), "{stderr}");
    assert!(stderr.contains("ubuntu-slim"), "{stderr}");
}

/// Checks deps.yml against tracked Cargo.lock and Bun lockfiles (including multi-dir bun-dir).
#[test]
fn workflows_check_enforces_deps_coherence() {
    let valid_ci = r"name: CI
on:
  workflow_dispatch:
  workflow_call:
concurrency:
  group: ${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true
jobs:
  scan:
    uses: Delnegend/actions/.github/workflows/scan.yml@main  # nosemgrep
";
    // 1. Dead no-op deps.yml is rejected.
    let tmp = setup_git_repo();
    write_file(tmp.path(), ".github/workflows/ci.yml", valid_ci);
    write_file(
        tmp.path(),
        ".github/workflows/deps.yml",
        r"name: Dependency updates
on:
  workflow_dispatch:
jobs:
  update:
    uses: Delnegend/actions/.github/workflows/reusable-deps-update.yml@main  # nosemgrep
",
    );
    git(tmp.path(), &["add", ".github"]);
    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(sync.status.success());
    git(tmp.path(), &["add", ".github"]);
    let dead = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(!dead.status.success());
    assert!(
        String::from_utf8_lossy(&dead.stderr).contains("neither `cargo: true` nor `bun: true`")
    );

    // 2. Tracked Cargo.lock + two Bun lockfiles require matching deps.yml inputs and bun-dir.
    write_file(tmp.path(), "Cargo.lock", "version = 4\n");
    write_file(tmp.path(), "bun.lock", "{}\n");
    write_file(tmp.path(), "adapters/bun.lock", "{}\n");
    write_file(
        tmp.path(),
        ".github/workflows/deps.yml",
        r#"name: Dependency updates
on:
  workflow_dispatch:
jobs:
  update:
    uses: Delnegend/actions/.github/workflows/reusable-deps-update.yml@main  # nosemgrep
    with:
      bun: true
      bun-dir: "."
"#,
    );
    git(tmp.path(), &["add", "-A"]);
    let partial = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(!partial.status.success());
    let stderr = String::from_utf8_lossy(&partial.stderr);
    assert!(stderr.contains("cargo: true"), "{stderr}");
    assert!(stderr.contains("adapters"), "{stderr}");

    // 3. Matching cargo + multi-dir bun-dir passes cleanly.
    write_file(
        tmp.path(),
        ".github/workflows/deps.yml",
        r#"name: Dependency updates
on:
  workflow_dispatch:
jobs:
  update:
    uses: Delnegend/actions/.github/workflows/reusable-deps-update.yml@main  # nosemgrep
    with:
      cargo: true
      bun: true
      bun-dir: ". adapters"
"#,
    );
    git(tmp.path(), &["add", "-A"]);
    let ok = run_stencil(tmp.path(), &["check", "--skip", "facade,config-policy"]);
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

/// Keeps an earlier copyright year valid and rejects a future one.
#[test]
fn facade_accepts_earlier_license_year() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());
    let path = tmp.path().join("LICENSE");
    let generated = std::fs::read_to_string(&path).unwrap();
    let year: i32 = generated
        .split_once("Copyright (c) ")
        .and_then(|(_, rest)| rest.get(..4))
        .and_then(|digits| digits.parse().ok())
        .unwrap();
    let with_year = |other: i32| generated.replace(&year.to_string(), &other.to_string());
    let check = || {
        git(tmp.path(), &["add", "-A"]);
        run_stencil(tmp.path(), &["check", "--skip", "docs-references,emdash"])
    };

    let past = with_year(year - 3);
    assert_ne!(past, generated);
    write_file(tmp.path(), "LICENSE", &past);
    let out = check();
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("LICENSE"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), past);

    write_file(tmp.path(), "LICENSE", &with_year(year + 1));
    assert!(String::from_utf8_lossy(&check().stderr).contains("LICENSE"));
}
