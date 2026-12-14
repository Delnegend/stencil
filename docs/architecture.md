# Architecture

`stencil` is a standalone Rust CLI and composite GitHub Action that keeps repository facades, language configuration policies, and Rust starter templates consistent across a multi-repo fleet.

## Pipeline

1. **Facade (`src/facade/`)**: Parses `README.yml` with strict unknown-field rejection (`serde-saphyr`), generates `README.md` and `LICENSE*` files, and checks on-disk drift.
2. **Policy Engine (`src/policy/`)**:
   - **Rust (`rust.rs`)**: Enforces an exact seven-day publish quarantine and syncs `clippy.toml`, `.cargo/config.toml`, `[profile.release]`, and strict `[lints.clippy]` / `[workspace.lints.clippy]` across single-crate and workspace repos using `cargo metadata --offline` and `toml_edit`. Sync writes 7 days.
   - **Bun (`bun.rs`)**: Enforces `bunfig.toml` `[install].minimumReleaseAge = 604800` beside every tracked `bun.lock` or `bun.lockb`. Sync writes the same value.
   - **Workflows (`workflows.rs`)**: Syncs canonical `.github/dependabot.yml` and `.github/workflows/auto-merge.yml` for GitHub-hosted repositories, and checks action pinning (Rule 14), no `${{ }}` in `run:` blocks (Rule 15), explicit `shell:` when `$VAR` is used (Rule 16), `ci.yml`/`release.yml` contracts (including semi-monthly `0 0 1,15 * *` release cron), and `deps.yml` lockfile coherence.
   - **Docs references (`docs.rs`)**: Ensures every `docs/**/*.md` file is linked from `README.md`.
   - **Em dashes (`emdash.rs`)**: Rejects `U+2014` in tracked text files.
   - **YAML filenames (`yaml.rs`)**: Requires `.yml` and `compose.yml` instead of `.yaml` or `docker-compose.yml`. Sync renames files without overwriting existing files, but does not update references. Stage renames in Git before checking again.
3. **Scaffolder (`src/init/`)**: `stencil init rust [--workspace]` writes a Day-0 Rust repository (`Cargo.toml`, `clippy.toml`, `.cargo/config.toml`, `.justfile`, `.github/workflows/`, `README.yml`, and `docs/`) and generates `README.md` and `LICENSE*`.

## Module Structure

- `src/main.rs` & `src/cli.rs`: `clap` entrypoint dispatching `sync` (default), `check`, and `init rust`.
- `src/git.rs`: Tracked file discovery via `git ls-files --stage -z` with filesystem fallback.
- `src/report.rs`: Human-readable and GitHub Actions (`::error`/`::notice`) reporting.
