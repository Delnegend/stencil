//! Repository policy checks and configuration synchronization.

/// Bun dependency installation policy.
pub mod bun;
/// Documentation reference policy.
pub mod docs;
/// Em dash policy for tracked text files.
pub mod emdash;
/// Rust workspace and tooling policy.
pub mod rust;
/// GitHub Actions workflow and Dependabot policy.
pub mod workflows;
/// YAML filename extension policy.
pub mod yaml;
