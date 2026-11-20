# Hollow

[![CI](https://github.com/DxrkCxt/hollow/actions/workflows/build.yml/badge.svg)](https://github.com/DxrkCxt/hollow/actions/workflows/build.yml)
[![Release](https://github.com/DxrkCxt/hollow/actions/workflows/release.yml/badge.svg)](https://github.com/DxrkCxt/hollow/actions/workflows/release.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)

A lightweight Minecraft *limbo* server written in Rust. It holds players in a
void world or a configured schematic while the backend is unavailable.

Author: **DxrkCxt**.

- Native Java Edition protocol support **1.7.2 → 26.3**.
- Async networking on Tokio with bounded connection queues and shared join data.
- BungeeCord, BungeeGuard, and Velocity (modern) info forwarding.
- MiniMessage formatting with gradients, rainbows, colours, decorations and click/hover events.
- Configure with `config.yml`, `HOLLOW_*` env vars, or CLI flags.
  One image, many instances. Menus, holograms, NPCs and scoreboards live
  as files under `settings/`.
- Console: `help`, `conn`, `mem`, `version`, `stop`.
- Clickable NPCs, holograms (`text_display` / `item_display` / armor stand /
  `auto`), chest menus, ItemJoin-style `joinItems`, and a TAB-style sidebar.
- Other players visible in the world; TAB-compatible sort; HMAC-signed
  LuckPerms prefixes/weights from the proxy.
- In-game `/spawn`, `/fly` and `/flyspeed`. Optional Sponge schematics with lighting from 1.13, world border from 1.8 and creative block picking from 1.21.4.
- Docker / Compose with a built-in `HEALTHCHECK`, plus a [Pterodactyl egg](pterodactyl/eggs/egg-hollow.json).

**Docs:** [architecture](docs/architecture.md) ·
[configuration](docs/configuration.md) ·
[deployment](docs/deployment.md) ·
[contributing](CONTRIBUTING.md)

## Quick start

```sh
cargo build --release --bin hollow
./target/release/hollow --bind 0.0.0.0:25567
```

Requires Rust **1.96** (`rust-toolchain.toml` pins it). On first start a
default `config.yml` plus `settings/{menus,holograms,npcs,scoreboard}/`
examples are written beside it. Edit those files or override main config
values with CLI flags, `--set`, or supported environment variables.

```sh
hollow --bind 0.0.0.0:25567 --max-players 0 --motd "<rainbow>lobby"
HOLLOW_PORT=25566 HOLLOW_FORWARDING=MODERN HOLLOW_FORWARDING_SECRET=@/run/secrets/velocity hollow
hollow --set traffic.maxPacketRate=800
hollow --healthcheck   # exit 0 if the configured port accepts TCP
```

The release workflow packages Windows x64, Linux x64 and arm64 (glibc and musl),
macOS arm64, and a Java launcher that also works as a Velocity or BungeeCord
plugin. Nix users can run `nix run . -- --help` from the checkout.
[Deployment guide](docs/deployment.md) · [GitHub Releases](https://github.com/DxrkCxt/hollow/releases)

## Docker

```sh
docker compose up --build
```

Or the published image:

```sh
docker pull ghcr.io/dxrkcxt/hollow:latest
docker run --rm -p 25567:25567 -e HOLLOW_BIND=0.0.0.0:25567 ghcr.io/dxrkcxt/hollow:latest
```

`compose.yml` publishes a host **port range**, so one command starts many
independently-addressable replicas:

```sh
docker compose up -d --scale hollow=10
```

## Configuration

Precedence, highest first: **CLI → environment → `config.yml` → defaults**.

The table lists common `HOLLOW_*` variables. Use `--set key.path=value` for
other `config.yml` keys.

| Variable | `config.yml` key | Notes |
|----------|--------------------|-------|
| `HOLLOW_BIND` | `bind.ip` + `bind.port` | `host:port`; `HOLLOW_HOST` / `HOLLOW_PORT` override either half |
| `HOLLOW_MAX_PLAYERS` | `maxPlayers` | `0` / `-1` = unlimited |
| `HOLLOW_MOTD` | `ping.description` | MiniMessage |
| `HOLLOW_VERSION_NAME`, `HOLLOW_PROTOCOL` | `ping.*` | |
| `HOLLOW_DIMENSION`, `HOLLOW_GAMEMODE`, `HOLLOW_SECURE_PROFILE` | top-level | |
| `HOLLOW_BRAND`, `HOLLOW_JOIN_MESSAGE`, `HOLLOW_PLAYER_LIST_USERNAME` | sections | setting the text auto-enables the section |
| `HOLLOW_HEADER`, `HOLLOW_FOOTER` | `headerAndFooter.*` | |
| `HOLLOW_BOSSBAR_TEXT/COLOR/DIVISION/HEALTH` | `bossBar.*` | |
| `HOLLOW_TITLE`, `HOLLOW_SUBTITLE`, `HOLLOW_TITLE_FADE_IN/STAY/FADE_OUT` | `title.*` | |
| `HOLLOW_FORWARDING[_TYPE]`, `HOLLOW_FORWARDING_SECRET`, `HOLLOW_FORWARDING_TOKENS` | `infoForwarding.*` | secret accepts `@file` |
| `HOLLOW_READ_TIMEOUT`, `HOLLOW_DEBUG_LEVEL`, `HOLLOW_LOG_PLAYERS_IP` | top-level | |
| `HOLLOW_WORKER_THREADS` | `workerThreads` | Tokio worker threads |
| `HOLLOW_TRAFFIC_ENABLE`, `HOLLOW_TRAFFIC_INTERVAL`, `HOLLOW_MAX_PACKET_SIZE`, `HOLLOW_MAX_PACKET_RATE`, `HOLLOW_MAX_PACKET_BYTES_RATE` | `traffic.*` | |

The environment map, the YAML reference, and `--healthcheck` are in
[docs/configuration.md](docs/configuration.md).

## Workspace

Members live under [`crates/`](crates/README.md). The graph is acyclic:

| Crate | Responsibility |
|-------|----------------|
| `hollow-protocol` | `ByteMessage`, protocol versions, packet registry, snapshots, NBT/UUID/JSON |
| `hollow-text` | component model, colours, legacy codes, gson, MiniMessage |
| `hollow-data` | shared config types (key, boss bar, title, ping, forwarding) |
| `hollow-world` | dimension types and the embedded per-version codec/tags registry |
| `hollow-server` | packets, pipeline, accept loop, configuration, commands, forwarding |
| `hollow` | umbrella re-exports **and** the `hollow` binary |

```sh
just check          # fmt --check + clippy -D warnings + tests
cargo run --release --bin hollow
```

See [docs/architecture.md](docs/architecture.md) for the connection lifecycle
and forwarding paths.

## Benchmark

The benchmark client measures time to Join Game. It supports compression and
can echo the advertised core pack:

```sh
cargo run --release --example bench -- --addr 127.0.0.1:25567 \
  --protocol 777 --players 1000 --concurrency 256 --hold 30 --known-core
```

Use a local Hollow instance with `infoForwarding.type: NONE` and
`maxPlayers: 0`.

## Continuous integration

- [`build.yml`](.github/workflows/build.yml) — rustfmt, clippy (`-D warnings`),
  cargo-deny, and a test/build matrix for Windows x64, Linux x64 and arm64, and macOS arm64.
- [`release.yml`](.github/workflows/release.yml) — on a `v*` tag, publishes a
  GitHub Release with six native binaries, a Java JAR and `SHA256SUMS.txt`.
- [`docker-publish.yml`](.github/workflows/docker-publish.yml) — pushes
  `ghcr.io/<owner>/hollow` on `main` and on `v*` tags.

## Cutting a release

```sh
# 1. bump [workspace.package] version in Cargo.toml, update CHANGELOG.md, commit
# 2. tag and push
git tag vX.Y.Z
git push origin vX.Y.Z
```

See [docs/deployment.md](docs/deployment.md) for systemd, Pterodactyl, and
proxy-forwarding notes.

## License

Distributed under the **GNU General Public License v3.0** (see [`LICENSE`](LICENSE)).
This is an independent Rust implementation derived from a GPLv3-licensed
Minecraft limbo server; it therefore remains under the GPLv3.
