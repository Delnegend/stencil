//! Rust project initialization and scaffold generation.

/// Templates used to populate a new Rust project.
pub mod templates;

use std::path::Path;

use crate::cli::InitRustArgs;
use crate::facade;

/// Creates a Rust project scaffold from the supplied initialization arguments.
///
/// # Errors
/// Returns an error if the arguments or destination are invalid, or a file cannot be written.
pub fn init_rust(args: &InitRustArgs) -> Result<bool, String> {
    if let Some(name) = args.name.as_deref() {
        validate_name(name.trim())?;
    }
    if std::fs::symlink_metadata(&args.dir).is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err(format!(
            "refusing to scaffold into symlink '{}'",
            args.dir.display()
        ));
    }
    std::fs::create_dir_all(&args.dir)
        .map_err(|err| format!("failed to create '{}': {err}", args.dir.display()))?;
    let root = args
        .dir
        .canonicalize()
        .map_err(|err| format!("failed to resolve '{}': {err}", args.dir.display()))?;

    let name = resolve_name(args.name.as_deref(), &root)?;
    let repo = resolve_repo(args.repo.as_deref(), &name)?;
    let files = build_rust_files(&name, &repo, args.workspace);

    check_destinations(&root, &files, args.force)?;

    for (rel, content) in &files {
        write_relative(&root, rel, content)?;
        println!("Created {rel}");
    }

    let facade_file = root.join("README.yml");
    let cfg = facade::load_sync_config(&facade_file)?;
    let facade_written = facade::sync_facade_file(&facade_file, &cfg)?;
    for rel in facade_written {
        println!("Generated {rel}");
    }

    Ok(true)
}

/// Resolves and validates the explicit or directory-derived project name.
fn resolve_name(explicit: Option<&str>, root: &Path) -> Result<String, String> {
    let name = match explicit {
        Some(name) => name.trim(),
        None => root
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "cannot infer project name from directory; pass --name".to_string())?,
    };
    validate_name(name)?;
    Ok(name.to_string())
}

/// Checks that a project name is valid and not reserved by Cargo or Rust.
fn validate_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let valid = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let normalized = name.replace('-', "_");
    let reserved = matches!(
        normalized.as_str(),
        "as" | "break"
            | "const"
            | "continue"
            | "crate"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "async"
            | "await"
            | "dyn"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
            | "try"
            | "gen"
            | "test"
            | "build"
            | "deps"
            | "examples"
            | "incremental"
    );
    if !valid || reserved || name == "_" {
        return Err(format!(
            "invalid project name '{name}': use a non-reserved Cargo name starting with a letter or underscore and containing only ASCII letters, digits, '-' or '_'"
        ));
    }
    Ok(())
}

/// Resolves and validates the GitHub repository slug for the project.
fn resolve_repo(explicit: Option<&str>, name: &str) -> Result<String, String> {
    let repo = explicit.map_or_else(
        || format!("Delnegend/{name}"),
        |repo| repo.trim().to_string(),
    );
    let valid = repo.split_once('/').is_some_and(|(owner, project)| {
        !owner.is_empty()
            && owner.len() <= 39
            && !owner.starts_with('-')
            && !owner.ends_with('-')
            && owner
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            && !project.is_empty()
            && project.len() <= 100
            && project != "."
            && project != ".."
            && project
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
    });
    if !valid {
        return Err(format!(
            "invalid repository '{repo}': expected a GitHub owner/repo slug"
        ));
    }
    Ok(repo)
}

/// Builds the paths and contents of the requested Rust project scaffold.
fn build_rust_files(name: &str, repo: &str, workspace: bool) -> Vec<(String, String)> {
    let mut files = Vec::new();
    if workspace {
        files.push((
            "Cargo.toml".to_string(),
            templates::workspace_root_cargo_toml(name, repo),
        ));
        files.push((
            format!("crates/{name}/Cargo.toml"),
            templates::workspace_member_cargo_toml(name),
        ));
        files.push((
            format!("crates/{name}/src/main.rs"),
            templates::MAIN_RS.to_string(),
        ));
    } else {
        files.push((
            "Cargo.toml".to_string(),
            templates::crate_cargo_toml(name, repo),
        ));
        files.push(("src/main.rs".to_string(), templates::MAIN_RS.to_string()));
    }

    files.push(("Cargo.lock".to_string(), templates::cargo_lock(name)));
    files.extend([
        (
            "clippy.toml".to_string(),
            templates::clippy_toml().to_string(),
        ),
        (
            ".cargo/config.toml".to_string(),
            templates::cargo_config_toml().to_string(),
        ),
        (".gitignore".to_string(), templates::GITIGNORE.to_string()),
        (".justfile".to_string(), templates::justfile(workspace)),
        (
            ".github/dependabot.yml".to_string(),
            templates::dependabot_yml().to_string(),
        ),
        (
            ".github/workflows/ci.yml".to_string(),
            templates::WORKFLOW_CI.to_string(),
        ),
        (
            ".github/workflows/deps.yml".to_string(),
            templates::WORKFLOW_DEPS.to_string(),
        ),
        (
            ".github/workflows/auto-merge.yml".to_string(),
            templates::auto_merge_yml().to_string(),
        ),
        (
            ".github/workflows/release.yml".to_string(),
            templates::workflow_release(name),
        ),
        ("README.yml".to_string(), templates::readme_yml(name, repo)),
        (
            "docs/architecture.md".to_string(),
            templates::docs_architecture(name, workspace),
        ),
        (
            "docs/development.md".to_string(),
            templates::docs_development(name),
        ),
        (
            "docs/deployment.md".to_string(),
            templates::docs_deployment(name, repo),
        ),
    ]);
    files
}

/// Rejects unsafe destinations and existing files unless overwriting is enabled.
fn check_destinations(root: &Path, files: &[(String, String)], force: bool) -> Result<(), String> {
    let mut existing = Vec::new();
    for rel in files.iter().map(|(rel, _)| rel.as_str()).chain([
        "README.md",
        "LICENSE-MIT",
        "LICENSE-APACHE",
    ]) {
        let mut path = root.to_path_buf();
        let mut components = Path::new(rel).components().peekable();
        while let Some(component) = components.next() {
            path.push(component);
            match std::fs::symlink_metadata(&path) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() {
                        return Err(format!(
                            "refusing to write through symlink '{}'",
                            path.display()
                        ));
                    }
                    if components.peek().is_some() && !metadata.is_dir() {
                        return Err(format!("'{}' is not a directory", path.display()));
                    }
                    if components.peek().is_none() {
                        if !metadata.is_file() {
                            return Err(format!("'{}' is not a regular file", path.display()));
                        }
                        if !force {
                            existing.push(rel);
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
                Err(err) => return Err(format!("failed to inspect '{}': {err}", path.display())),
            }
        }
    }
    if existing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "refusing to overwrite existing files (pass --force to overwrite): {}",
            existing.join(", ")
        ))
    }
}

/// Writes a generated file relative to the project root, creating its parent directories.
fn write_relative(root: &Path, rel: &str, content: &str) -> Result<(), String> {
    let dest = root.join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
    }
    std::fs::write(&dest, content)
        .map_err(|err| format!("failed to write '{}': {err}", dest.display()))
}
