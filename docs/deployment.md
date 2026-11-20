# Deployment

## Binary

Requires a Rust toolchain that matches `rust-toolchain.toml` (MSRV **1.96**).

```sh
cargo build --release --bin hollow
# → target/release/hollow   (.exe on Windows)
```

The tagged release workflow packages six native binaries, a JAR and `SHA256SUMS.txt`.

| File | Target |
|------|--------|
| `hollow-vX.Y.Z-windows-x64.exe` | Windows x64 (MSVC) |
| `hollow-vX.Y.Z-linux-x64` | Linux x64 (glibc) |
| `hollow-vX.Y.Z-linux-x64-musl` | Linux x64 (static, musl) |
| `hollow-vX.Y.Z-linux-arm64` | Linux arm64 (glibc) |
| `hollow-vX.Y.Z-linux-arm64-musl` | Linux arm64 (static, musl) |
| `hollow-vX.Y.Z-macos-arm64` | macOS Apple Silicon |
| `hollow-vX.Y.Z.jar` | Java 17+ launcher and Velocity/BungeeCord plugin |

```sh
chmod +x hollow-vX.Y.Z-linux-x64
./hollow-vX.Y.Z-linux-x64 --bind 0.0.0.0:25567
```

## Java and Nix

Use `java -jar hollow-vX.Y.Z.jar --help` to pass regular Hollow CLI arguments.
For Velocity or BungeeCord, install the JAR in the proxy's `plugins/` directory.
The proxy manages the native process in the Hollow plugin data directory and
keeps the listener on loopback. Point the proxy backend to `127.0.0.1:25567`
or to the port set in the Hollow plugin's `config.yml`. Use the same forwarding
mode and credentials on both sides. [Java wrapper](../java-wrapper/README.md)

From a Nix checkout with flakes enabled, use `nix build .#hollow` to build,
or `nix run . -- --help` to run immediately. The flake provides Linux x64,
Linux arm64 and macOS arm64 packages.

## Docker

```sh
docker pull ghcr.io/dxrkcxt/hollow:latest
docker run --rm -p 25567:25567 \
  -e HOLLOW_BIND=0.0.0.0:25567 \
  ghcr.io/dxrkcxt/hollow:latest
```

The publish workflow builds Linux x64 and arm64 images. At runtime the image

- runs as uid `10001` (`hollow`),
- uses `/data` as the working directory (generated `config.yml` and `settings/` live here),
- exposes `25567`,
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
as a custom egg. The installer pulls the Linux x64 GitHub Release binary
(glibc, Debian yolk). Startup is:

```
./hollow --bind 0.0.0.0:{{SERVER_PORT}}
```

Egg variables become `HOLLOW_*` in the container, so MOTD, max players,
forwarding, and log level are editable from the panel without opening
`config.yml`.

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
ExecStart=/usr/local/bin/hollow --bind 0.0.0.0:25567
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

To route a RustyConnector family through Velocity, register Hollow using the
[family bridge](rustyconnector.md).

## Releasing

```sh
# 1. set [workspace.package] version in Cargo.toml, update CHANGELOG.md, commit
# 2. tag and push
git tag vX.Y.Z
git push origin vX.Y.Z
```

`release.yml` builds and checksums the native binaries and the JAR, then publishes
a GitHub Release. `docker-publish.yml` publishes images from `main` and version
tags, including `:latest` on default-branch pushes.
