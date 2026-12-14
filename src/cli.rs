use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Top-level command-line arguments.
#[derive(Debug, Parser)]
#[command(
    name = "stencil",
    version,
    about = "Opinionated CLI for repo facades, Rust/Bun config sync, policy checks, and Rust scaffolding."
)]
pub struct Cli {
    /// Optional command to execute; absence selects synchronization.
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Path to target directory or README.yml when running without a subcommand (defaults to sync).
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
}

/// Available top-level operations.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Generate and sync managed files (README.md, LICENSE*, clippy.toml, .cargo/config.toml, Cargo.toml, bunfig.toml, dependabot.yml, auto-merge.yml).
    Sync(SyncArgs),

    /// Verify all applicable repo standards without modifying files.
    Check(CheckArgs),

    /// Scaffold a new project from an opinionated starter template.
    Init(InitArgs),
}

/// Arguments for synchronizing managed files.
#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Target repository directory or README.yml path.
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

/// Arguments for checking repository standards.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Target repository directory or README.yml path.
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Checks to skip: facade, config-policy, workflows, docs-references, emdash, yaml-extension, compose-filename.
    #[arg(long = "skip", value_name = "CHECK")]
    pub skip: Vec<String>,

    /// Output format (auto detects `GITHUB_ACTIONS`).
    #[arg(long = "format", value_enum, default_value_t = OutputFormat::Auto)]
    pub format: OutputFormat,
}

/// Requested output format for check results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// Choose a format based on the execution environment.
    Auto,
    /// Emit human-readable output.
    Human,
    /// Emit GitHub Actions annotations.
    Github,
}

/// Arguments for selecting a project scaffold.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Type of project to initialize.
    #[command(subcommand)]
    pub kind: InitKind,
}

/// Supported project scaffold types.
#[derive(Debug, Subcommand)]
pub enum InitKind {
    /// Scaffold a new Rust repository wired to Delnegend/actions and stencil policies.
    Rust(InitRustArgs),
}

/// Options for initializing a Rust project.
#[derive(Debug, Args)]
pub struct InitRustArgs {
    /// Target directory to scaffold into.
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Create a Cargo workspace layout with crates/<name> instead of a single crate.
    #[arg(long)]
    pub workspace: bool,

    /// Project/crate name (defaults to directory name).
    #[arg(long)]
    pub name: Option<String>,

    /// GitHub repository slug in owner/repo format (defaults to Delnegend/<name>).
    #[arg(long)]
    pub repo: Option<String>,

    /// Overwrite existing files if present.
    #[arg(long)]
    pub force: bool,
}
