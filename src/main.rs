//! Command-line entry point for repository synchronization, checks, and scaffolding.

/// Command-line argument definitions.
mod cli;
/// Repository facade generation and validation.
mod facade;
/// Discovery of tracked repository files.
mod git;
/// Project scaffolding.
mod init;
/// Repository policy synchronization and checks.
mod policy;
/// Human-readable and GitHub Actions reporting.
mod report;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;

use crate::cli::{CheckArgs, Cli, Command, InitKind, SyncArgs};
use crate::report::{Reporter, ResolvedFormat};

/// Parse the command line, execute the requested operation, and select an exit code.
fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Command::Sync(args)) => run_sync(&args),
        Some(Command::Check(args)) => run_check(&args),
        Some(Command::Init(args)) => match args.kind {
            InitKind::Rust(rust_args) => init::init_rust(&rust_args),
        },
        None => {
            let path = cli.path.unwrap_or_else(|| PathBuf::from("."));
            run_sync(&SyncArgs { path })
        }
    };

    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Resolve a target path to its repository root and optional explicit facade file.
fn resolve_root(path: &Path) -> Result<(PathBuf, Option<PathBuf>), String> {
    let metadata = std::fs::metadata(path)
        .map_err(|err| format!("cannot access '{}': {err}", path.display()))?;
    if metadata.is_dir() {
        let canonical = path
            .canonicalize()
            .map_err(|err| format!("cannot resolve '{}': {err}", path.display()))?;
        Ok((canonical, None))
    } else {
        if std::fs::symlink_metadata(path)
            .map_err(|err| format!("cannot access '{}': {err}", path.display()))?
            .file_type()
            .is_symlink()
        {
            return Err(format!(
                "facade file '{}' must not be a symlink",
                path.display()
            ));
        }
        let canonical_file = path
            .canonicalize()
            .map_err(|err| format!("cannot resolve '{}': {err}", path.display()))?;
        let parent = canonical_file
            .parent()
            .ok_or_else(|| format!("path '{}' has no parent directory", path.display()))?
            .to_path_buf();
        Ok((parent, Some(canonical_file)))
    }
}

/// Synchronize managed repository files for the requested target.
fn run_sync(args: &SyncArgs) -> Result<bool, String> {
    let (root, explicit_facade) = resolve_root(&args.path)?;
    let mut actions = Vec::new();

    if let Some(facade_file) = explicit_facade {
        let cfg = facade::load_sync_config(&facade_file)?;
        actions.extend(policy::yaml::sync_yaml_extensions(
            &root,
            std::iter::once(facade_file.as_path()),
        )?);
        let facade_file = policy::yaml::canonical_path(&facade_file).unwrap_or(facade_file);
        let written = facade::sync_facade_file(&facade_file, &cfg)?;
        actions.extend(written);
    } else {
        let facade = facade::find_facade_file(&root)
            .map(|path| facade::load_sync_config(&path).map(|cfg| (path, cfg)))
            .transpose()?;
        let tracked = git::discover_tracked(&root)?;
        actions.extend(policy::yaml::sync_yaml_extensions(
            &root,
            tracked.files.iter().map(PathBuf::as_path),
        )?);
        if let Some((facade_file, cfg)) = facade {
            let facade_file = if facade_file.is_file() {
                facade_file
            } else {
                policy::yaml::canonical_path(&facade_file).unwrap_or(facade_file)
            };
            actions.extend(facade::sync_facade_file(&facade_file, &cfg)?);
        }
        actions.extend(policy::rust::sync_rust(&root, &tracked)?);
        actions.extend(policy::bun::sync_bun(&root, &tracked)?);
        actions.extend(policy::workflows::sync_workflows(&root, &tracked)?);
    }

    if actions.is_empty() {
        println!("Everything is already in sync.");
    } else {
        for item in actions {
            println!("Synced {item}");
        }
    }
    Ok(true)
}

/// Normalize skip arguments into a set of check names.
fn parse_skips(raw: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for entry in raw {
        for part in entry.split(|c: char| c == ',' || c.is_whitespace()) {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                out.insert(trimmed.to_string());
            }
        }
    }
    out
}

/// Run the selected repository checks and report their findings.
fn run_check(args: &CheckArgs) -> Result<bool, String> {
    let (root, explicit_facade) = resolve_root(&args.path)?;
    let skips = parse_skips(&args.skip);
    let format = ResolvedFormat::resolve(args.format);
    let mut reporter = Reporter::new(&root, format);

    if let Some(facade_file) = explicit_facade {
        if !skips.contains("yaml-extension") {
            policy::yaml::check_yaml_extension(&facade_file, &mut reporter);
        }
        if !skips.contains("compose-filename") {
            policy::yaml::check_compose_filename(&facade_file, &mut reporter);
        }
        if !skips.contains("facade") {
            facade::check_facade_file(&facade_file, &mut reporter);
        }
    } else {
        let tracked = git::discover_tracked(&root)?;
        if !skips.contains("yaml-extension") {
            for path in &tracked.files {
                policy::yaml::check_yaml_extension(path, &mut reporter);
            }
        }
        if !skips.contains("compose-filename") {
            for path in &tracked.files {
                policy::yaml::check_compose_filename(path, &mut reporter);
            }
        }

        if !skips.contains("facade") {
            facade::check_facade_dir(&root, &mut reporter);
        }
        if !skips.contains("config-policy") {
            policy::rust::check_rust(&root, &tracked, &mut reporter);
            policy::bun::check_bun(&tracked, &mut reporter);
        }
        if !skips.contains("workflows") {
            policy::workflows::check_workflows(&root, &tracked, &mut reporter);
        }
        if !skips.contains("docs-references") {
            policy::docs::check_docs_references(&root, &mut reporter);
        }
        if !skips.contains("emdash") {
            policy::emdash::check_emdash(&tracked, &mut reporter);
        }
    }

    if reporter.error_count() == 0 {
        println!("All stencil checks passed.");
        Ok(true)
    } else {
        Ok(false)
    }
}
