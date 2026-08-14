# Deployment

## Binary

Requires a Rust toolchain that matches `rust-toolchain.toml` (MSRV **1.96**).

```sh
cargo build --release --bin hollow
# → target/release/hollow   (.exe on Windows)
```

Tagged GitHub Releases attach four artifacts plus `SHA256SUMS.txt`:

| File | Target |
|------|--------|
| `hollow-vX.Y.Z-windows-x64.exe` | Windows x64 (MSVC) |
| `hollow-vX.Y.Z-linux-x64` | Linux x64 (glibc) |
| `hollow-vX.Y.Z-linux-x64-musl` | Linux x64 (static, musl) |
| `hollow-vX.Y.Z-linux-arm64` | Linux arm64 (glibc) |
| `hollow-vX.Y.Z-linux-arm64-musl` | Linux arm64 (static, musl) |
| `hollow-vX.Y.Z-macos-arm64` | macOS Apple Silicon |

```sh
chmod +x hollow-v1.0.0-linux-x64
./hollow-v1.0.0-linux-x64 --bind 0.0.0.0:25565
```

## Docker

```sh
docker pull ghcr.io/dxrkcxt/hollow:latest
docker run --rm -p 25565:25565 \
  -e HOLLOW_BIND=0.0.0.0:25565 \
  ghcr.io/dxrkcxt/hollow:latest
```

The image:

- runs as uid `10001` (`hollow`),
- uses `/data` as the working directory (generated `settings.yml` lives here),
- exposes `25565`,
- probes itself with `hollow --healthcheck`.

Build locally:

```sh
docker build -t hollow .
```

## Compose

[`compose.yml`](../compose.yml) publishes a **port range**, so one command
starts many independently-addressable replicas:

```sh
docker compose up --build            # one instance, local build
docker compose up -d --scale hollow=10
```

Each replica is configured through `HOLLOW_*`. Give an individually-tuned
instance its own service block (there is a commented example in the file).

## Pterodactyl

Import [`pterodactyl/eggs/egg-hollow.json`](../pterodactyl/eggs/egg-hollow.json)
as a custom egg. The installer pulls the matching GitHub Release binary
(glibc, Debian yolk). Startup is:

```
./hollow --bind 0.0.0.0:{{SERVER_PORT}}
```

Egg variables become `HOLLOW_*` in the container, so MOTD, max players,
forwarding, and log level are editable from the panel without opening
`settings.yml`.

Use `hollow-vX.Y.Z-linux-x64-musl` on an Alpine yolk if you prefer a static
binary; the Debian egg is the supported default.

## Systemd (sketch)

```ini
[Unit]
Description=Hollow limbo
After=network.target

[Service]
Type=simple
User=hollow
WorkingDirectory=/var/lib/hollow
ExecStart=/usr/local/bin/hollow --bind 0.0.0.0:25565
Restart=on-failure
Environment=HOLLOW_DEBUG_LEVEL=2

[Install]
WantedBy=multi-user.target
```

## Behind a proxy

- **Velocity (modern):** `HOLLOW_FORWARDING=MODERN` and
  `HOLLOW_FORWARDING_SECRET=@/run/secrets/velocity` (or the literal secret).
  The secret must match the forwarding secret in `velocity.toml`.
- **BungeeCord (legacy):** `HOLLOW_FORWARDING=LEGACY`. Only do this on a
  private network — anyone who can reach the port can spoof a profile.
- **BungeeGuard:** `HOLLOW_FORWARDING=BUNGEE_GUARD` and
  `HOLLOW_FORWARDING_TOKENS` (comma-separated or `@file`).

Never expose `LEGACY` or an empty-token `BUNGEE_GUARD` on the public internet.

## Releasing

```sh
# 1. set [workspace.package] version in Cargo.toml, update CHANGELOG.md, commit
# 2. tag and push
git tag v1.0.0
git push origin v1.0.0
```

`release.yml` builds the four binaries, checksums them, and publishes a GitHub
Release. `docker-publish.yml` pushes `ghcr.io/<owner>/hollow:<version>` (and
`:latest` from `main`).
