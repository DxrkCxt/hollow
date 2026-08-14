# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Protocol **26.2** (776).
- Player skins from Velocity / BungeeCord / BungeeGuard forwarding.
- Configurable spawn, view distance, fly, hardcore, world time, keep-alive interval, compression, favicon, action bar.
- Void-fall teleport back to spawn.
- Clickable NPCs and chest menus with `{player}` `{online}` `{max}` `{ping}` `{uuid}` `{version}` placeholders.
- World holograms: `text_display`, `item_display`, armor-stand, and `auto`
  (modern + legacy in one block).
- Actions: `send_server`, `open_menu`, `message`, `close`, `custom` (`hollow:action` plugin message).

### Changed
- Workspace members now live under `crates/`. `cargo run` from the repository
  root still builds the `hollow` binary (`default-members`).
- Pinned the toolchain to **1.96.0** via `rust-toolchain.toml` and the Docker
  builder image (`rust:1.96-slim-bookworm`).
- Workspace-wide rustc/clippy lints (`unsafe_code = forbid`, `dbg_macro = deny`).
- CI runs `cargo fmt --check`, clippy, cargo-deny, and doctests before the
  cross-platform test/build matrix.
- Release workflow also publishes a static **linux-x64-musl** binary.

### Added
- `rustfmt.toml`, `clippy.toml`, `deny.toml`, `.editorconfig`,
  `.cargo/config.toml` (`cargo lint`, `cargo xtest`), `rust-analyzer.toml`,
  `Justfile`.
- Documentation under `docs/` (architecture, configuration, deployment).
- `CONTRIBUTING.md`, `SECURITY.md`, GitHub issue/PR templates, Dependabot.
- Official Pterodactyl egg (`pterodactyl/eggs/egg-hollow.json`) with
  first-class `HOLLOW_*` panel variables.

## [1.0.0] — 2026-08-14

Initial **Hollow** release.

### Added
- Async Minecraft *limbo* server on `tokio` (no thread-per-player).
- Multi-version support: protocol **1.7.2 → 26.1**.
- BungeeCord (legacy), BungeeGuard, and Velocity (modern) info forwarding.
- Full MiniMessage text format and drop-in `settings.yml` configuration.
- Console commands: `help`, `conn`, `mem`, `version`, `stop`.
- **Full env/CLI configuration** (itzg-style): every `settings.yml` key is
  exposed as a `HOLLOW_*` environment variable, the common ones as CLI flags,
  plus a `--set key.path=value` escape hatch. Overrides are layered onto the
  YAML before parsing, so they reuse all of the file's validation. Precedence:
  CLI > environment > `settings.yml` > built-in defaults.
- **`hollow --healthcheck`** — self-contained TCP probe (exit 0 up / 1 down),
  wired into the Docker image as a `HEALTHCHECK`.
- **Docker** image (`Dockerfile`) and **Compose** file (`compose.yml`) with a
  port-range publish for one-command multi-instance scaling.
- CI: cross-platform build/test/clippy matrix and a GHCR image-publish
  workflow.

### Structure
- Cargo workspace of focused crates: `hollow-protocol`, `hollow-text`,
  `hollow-data`, `hollow-world`, `hollow-server`, and the umbrella `hollow`
  (library + binary).
