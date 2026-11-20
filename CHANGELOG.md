# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Config layout: main knobs in `config.yml`; menus, holograms, NPCs and
  scoreboards as individual files under `settings/{menus,holograms,npcs,scoreboard}/`.
  Legacy `settings.yml` is still loaded if `config.yml` is absent.
- TAB-style sidebar scoreboard (`||` left/right, `display-condition`,
  1.20.3+ number format, `/sb` toggle, placeholder refresh).
- Protocols **26.2** (776) and **26.3** (777), including 26.3 registry, block
  state, item and lighting data generated from Mojang's server JAR.
- Player skins from Velocity / BungeeCord / BungeeGuard forwarding.
- Optional signed Mojang skins for direct Java connections and authenticated
  Floodgate and EduFloodgate support for trusted upstream peers.
- Configurable spawn, view distance, fly, hardcore, world time, keep-alive interval, compression, favicon, action bar.
- Void-fall teleport back to spawn.
- Clickable NPCs and chest menus with `{player}` `{online}` `{max}` `{ping}` `{uuid}` `{version}` placeholders.
- World holograms: `text_display`, `item_display`, armor-stand, and `auto`
  (modern + legacy in one block).
- Modern Display extras on holograms: `shadow`, `seeThrough`, `alignment`,
  `opacity`, `scale`, `translation`, `rotation`, `viewRange`, `shadowRadius`,
  `shadowStrength`, `brightness`, `glowColor`, `itemDisplay`.
- Sponge schematic worlds (`world.schematic`), in-game `/spawn` and `/fly`,
  LuckPerms prefix/suffix in TAB (HMAC-signed proxy plugin message only),
  Known Packs (1.21, 1.21.1 and 1.21.5+ can load registry NBT locally),
  Dialog/Timeline tags, 26.1+ clock time packet, lossy UTF-8 nicks.
- Schematic chunks with sky and block light from Minecraft 1.13, static
  borders from 1.8, and creative block picking from 1.21.4.
- Java launcher and proxy plugin JAR, a Nix flake, and Linux arm64 images.
- Actions: `send_server`, `open_menu`, `message`, `close`, `custom` (`hollow:action` plugin message).
- TAB-compatible tab-list sorting (`scoreboard-teams` / `sorting-types`:
  `GROUPS`, `PERMISSIONS`, `PLACEHOLDER`, `PLACEHOLDER_A_TO_Z` / `Z_TO_A`,
  `PLACEHOLDER_LOW_TO_HIGH` / `HIGH_TO_LOW`, `LUCKPERMS_WEIGHT`, `|` same-priority,
  `case-sensitive-sorting`).
- Signed custom placeholders on `luckperms.placeholdersChannel` (and BungeeCord
  `Forward`), plus LuckPerms v2 `weight` so the tab list sorts by LP priority.
- Use version-specific display hologram metadata indices. Use player entity
  type **156** on 26.2.
- Other players are visible in the world (`player.seeOthers`) and move with you.
- ItemJoin-style `joinItems` hotbar / inventory items: click, right-click, or
  drop runs `onClick` (open a menu, send to a server, …). `locked` blocks move/drop.

### Fixed
- Wait for the outstanding Configuration KeepAlive response before sending
  Finish Configuration. This prevents a vanilla 26.3 codec transition race.
- Use empty light masks in the void End on 26.3 to avoid transmitting zero
  light arrays in all 25 chunks.
- 26.2 play Login (`clientbound/minecraft:login`) now writes the `online_mode`
  boolean before `enforces_secure_chat`. The packet was one byte short, so
  the client hit EOF after Finish Configuration.
- 26.2 no longer syncs `minecraft:sulfur_cube_archetype`. Listing those
  entries with Known Packs (`has_data=false`) makes the client parse them
  from the vanilla pack, which fails (`Failed to parse … from pack vanilla`).
  The registry is optional when omitted.
- 26.2 `codec_26_2.nbt` is rebuilt from the official 26.2 client datapack
  (including `bounce`, `sulfur_cube_hot`, `sulfur_caves`) instead of a 26.1
  dump with hand-patched names. Known Packs treat any `minecraft:core` as a
  match so Fabric clients omit NBT instead of receiving stale compounds.
- 1.21.5+ no longer skip Registry Data when the client already knows
  `minecraft:core`. Known Packs only omit per-entry NBT; skipping the packets
  left `minecraft:painting_variant` (and every other synchronized registry)
  out of the session, so 26.2 crashed in `finish_configuration` /
  `loadOnlyTags`.
- 26.2 `login_finished` now includes the session UUID; Login Success uses the
  connecting player's name, UUID, and skin properties instead of the TAB dummy.
- 1.20.5+ join items / menus now send `custom_name` and `lore` as item
  components (they were dropped after the NBT slot format went away).
- `compression.level` is applied to outbound frames instead of always using 6.
- Allocate remote-player entity IDs from a counter that no longer wraps at
  20,000 accepted connections.

### Changed
- Reuse framed Play packet groups, keep burst traffic history sparse, and
  share optional rich TAB names. Construct vectored write descriptors during
  socket polls to reduce retained state per connection.
- Dropped the dead `netty` block (`transportType`, `bossGroup`). Tokio already
  picks the OS reactor. Worker count is `workerThreads` (`HOLLOW_WORKER_THREADS`);
  `netty.threads.workerGroup` is still read as a fallback.
- Renamed `LimboConfig` / `LimboServer` to `HollowConfig` / `HollowServer`.
- Default bind port is **25567**.
- `HollowConfig` is grouped (`spawn`, `world`, `player`, `traffic`,
  `presentation`). LuckPerms / tab-sort settings live in `hollow-data`.
- Move slot encoding to `packets/play/slot.rs`. Use generated Prismarine item
  tables through 26.1 and Mojang's item data for 26.3.
- `hollow-server` is layered: `configuration/` (YAML + overlays),
  `connection/` (pipeline), `packets/` (wire), `play/` (join/leave + inbound
  facade for tab, LuckPerms, commands, world), `server/` (process).
- Workspace members now live under `crates/`. `cargo run` from the repository
  root still builds the `hollow` binary (`default-members`).
- Pinned the toolchain to **1.96.0** via `rust-toolchain.toml` and the Docker
  builder image (`rust:1.96-slim-bookworm`).
- Workspace-wide rustc/clippy lints (`unsafe_code = forbid`, `dbg_macro = deny`).
- CI runs rustfmt, Clippy and cargo-deny alongside the test/build matrix.
  The matrix runs unit tests and doctests on Windows x64, Linux x64 and arm64,
  and macOS arm64.
- Release workflow packages six native binaries, including Linux x64 and arm64
  musl builds, plus the Java JAR and checksums.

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
