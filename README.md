# Hollow

[![CI](https://github.com/DxrkCxt/hollow/actions/workflows/build.yml/badge.svg)](https://github.com/DxrkCxt/hollow/actions/workflows/build.yml)
[![Release](https://github.com/DxrkCxt/hollow/actions/workflows/release.yml/badge.svg)](https://github.com/DxrkCxt/hollow/actions/workflows/release.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)

A lightweight Minecraft *limbo* server written in Rust. It holds players in an
empty world while the backend is unavailable, sending only the packets needed
to log a client in and keep the connection alive.

Author: **DxrkCxt**.

- Native protocol support **1.7.2 → 26.2** — no ViaVersion.
- Async on `tokio` (no thread-per-player). ~18 KB RAM and effectively no CPU
  per held connection; see [Benchmark](#benchmark).
- BungeeCord, BungeeGuard, and Velocity (modern) info forwarding.
- Full MiniMessage (gradient, rainbow, colours, decorations, click/hover).
- Configure with `settings.yml`, `HOLLOW_*` env vars, or CLI flags.
  One image, many instances.
- Console: `help`, `conn`, `mem`, `version`, `stop`.
- Clickable NPCs and custom chest menus (`send_server`, `open_menu`, `custom` plugin message) with `{player}` / `{online}` / `{ping}` placeholders.
- Docker / Compose with a built-in `HEALTHCHECK`, plus a [Pterodactyl egg](pterodactyl/eggs/egg-hollow.json).

**Docs:** [architecture](docs/architecture.md) ·
[configuration](docs/configuration.md) ·
[deployment](docs/deployment.md) ·
[contributing](CONTRIBUTING.md)

## Quick start

```sh
cargo build --release --bin hollow
./target/release/hollow --bind 0.0.0.0:25565
```

Requires Rust **1.96** (`rust-toolchain.toml` pins it). On first start a
default `settings.yml` is written next to the process; edit it or override
everything with flags / env.

```sh
hollow --bind 0.0.0.0:25565 --max-players 0 --motd "<rainbow>lobby"
HOLLOW_PORT=25566 HOLLOW_FORWARDING=MODERN HOLLOW_FORWARDING_SECRET=@/run/secrets/velocity hollow
hollow --set traffic.maxPacketRate=800
hollow --healthcheck   # exit 0 if the configured port accepts TCP
```

Prebuilt binaries for Windows x64, Linux x64 (glibc + musl), and macOS arm64
are attached to every [GitHub Release](https://github.com/DxrkCxt/hollow/releases).

## Docker

```sh
docker compose up --build
```

Or the published image:

```sh
docker pull ghcr.io/dxrkcxt/hollow:latest
docker run --rm -p 25565:25565 -e HOLLOW_BIND=0.0.0.0:25565 ghcr.io/dxrkcxt/hollow:latest
```

`compose.yml` publishes a host **port range**, so one command starts many
independently-addressable replicas:

```sh
docker compose up -d --scale hollow=10
```

## Configuration

Precedence, highest first: **CLI → environment → `settings.yml` → defaults**.

Every YAML key has a `HOLLOW_*` counterpart. A selection:

| Variable | `settings.yml` key | Notes |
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
| `HOLLOW_TRANSPORT_TYPE`, `HOLLOW_WORKER_THREADS` | `netty.*` | |
| `HOLLOW_TRAFFIC_*` | `traffic.*` | |

The full map, the YAML reference, and `--healthcheck` are in
[docs/configuration.md](docs/configuration.md).

## Workspace

Members live under [`crates/`](crates/README.md). The graph is acyclic:

| Crate | Responsibility |
|-------|----------------|
| `hollow-protocol` | `ByteMessage`, protocol versions, packet registry, snapshots, NBT/UUID/JSON |
| `hollow-text` | component model, colours, legacy codes, gson, MiniMessage |
| `hollow-data` | shared config types (key, boss bar, title, ping, forwarding, transport) |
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

Load test of **10,000 players** performing the full join sequence (handshake →
login → configuration → play) and then held in *Play* for 60 s echoing
keep-alives, using the bundled `bench` example. The numbers below are a single
real run, not estimates.

**Test machine:** AMD Ryzen 9 7950X3D (16C/32T) · 64 GB RAM · Windows 11 ·
loopback (client and server on the same host) · `--release` build, 32 worker
threads, traffic limiter on, per-connection logging off (`HOLLOW_DEBUG_LEVEL=1`).

| Metric | Result |
|--------|--------|
| Players joined | **10,000 / 10,000** (100%), 0 failed |
| Peak concurrent | 10,000 |
| Time to join all 10k | **~2.5 s** (≈ **4,000 joins/s** avg; ~5,000 in the first 0.5 s) |
| Latency to *play-ready* | p50 **21 ms** · p90 537 ms · p99 1565 ms · max 2068 ms |
| Latency to tcp-connect | p50 0.7 ms · p90 506 ms · p99 1542 ms |
| **Server CPU** holding 10k | **≈ 1% of 32 threads (~0.3 core)** |
| **Server RAM** holding 10k | **≈ 200 MB RSS** (idle 28 MB → **~18 KB / player**) |
| Sustained I/O | 1058 MiB over 60 s (~17 MiB/s, keep-alive echo) |

### Cost per player

Derived from the 10k run (steady state minus the idle baseline, divided by 10,000):

| Resource | Per connected player | Notes |
|----------|----------------------|-------|
| **RAM** | **≈ 18 KB** | (200 MB − 28 MB idle) / 10,000 |
| **CPU** | **≈ nothing** | 10k players cost ~0.3 of one core *total* |
| **Network** | **≈ 100 KB once, then ~0** | Join sends registry/codec + chunks; then a keep-alive every 5 s |

On top of that there is a **fixed ~28 MB baseline** per process.

A connected limbo player is **~18 KB of RAM and effectively no CPU**. RAM is
the binding resource: ~28 MB base + 18 KB × players (e.g. ~1 GB for ~55k,
~2 GB for ~110k). The join burst is the only real work; holding players
afterwards is almost free. On a single host the practical test ceiling is the
OS ephemeral-port range and the load generator, not the server.

Reproduce (start the server with `infoForwarding: NONE` and `maxPlayers: 0`):

```sh
cargo run --release --example bench -- --addr 127.0.0.1:25565 --players 10000 --concurrency 1000 --hold 60
```

## Continuous integration

- [`build.yml`](.github/workflows/build.yml) — rustfmt, clippy (`-D warnings`),
  cargo-deny, and a test/build matrix for Windows x64, Linux x64, macOS arm64.
- [`release.yml`](.github/workflows/release.yml) — on a `v*` tag, publishes a
  GitHub Release with the four binaries and `SHA256SUMS.txt`.
- [`docker-publish.yml`](.github/workflows/docker-publish.yml) — pushes
  `ghcr.io/<owner>/hollow` on `main` and on `v*` tags.

## Cutting a release

```sh
# 1. bump [workspace.package] version in Cargo.toml, update CHANGELOG.md, commit
# 2. tag and push
git tag v1.0.0
git push origin v1.0.0
```

See [docs/deployment.md](docs/deployment.md) for systemd, Pterodactyl, and
proxy-forwarding notes.

## License

Distributed under the **GNU General Public License v3.0** (see [`LICENSE`](LICENSE)).
This is an independent Rust implementation derived from a GPLv3-licensed
Minecraft limbo server; it therefore remains under the GPLv3.
