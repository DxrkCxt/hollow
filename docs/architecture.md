# Architecture

Hollow is a Cargo workspace of six crates under [`crates/`](../crates/README.md).
The graph is acyclic: protocol and text sit at the bottom, the binary at the top.

```
                    ┌─────────────┐
                    │   hollow    │  binary + umbrella re-exports
                    └──────┬──────┘
                           │
                    ┌──────▼──────┐
                    │hollow-server│  accept loop, pipeline, packets, config
                    └──┬───┬───┬──┘
           ┌───────────┘   │   └───────────┐
           ▼               ▼               ▼
    ┌────────────┐  ┌────────────┐  ┌────────────┐
    │hollow-world│  │hollow-data │  │hollow-text │
    └─────┬──────┘  └─────┬──────┘  └─────┬──────┘
          │               │               │
          │               └───────┬───────┘
          │                       ▼
          │               ┌───────────────┐
          └──────────────►│hollow-protocol│
                          └───────────────┘
```

## Crates

**`hollow-protocol`** is the wire layer. `ByteMessage` is the owned buffer
used for every packet. `registry::Version` enumerates every supported protocol
number (1.7.2 → 26.1). The per-(state, version) packet-id registry lives next
to it. Helpers cover NBT (including gzip Java compounds), UUID, and JSON
detection. Nothing above this crate needs to know how a varint is written.

**`hollow-text`** is the chat stack: component model, named/RGB colours with
pre-1.16 downsampling, four gson profiles, legacy `&`/`§` codes, and a full
MiniMessage parser/serializer. `write_component` picks NBT (≥ 1.20.3) or JSON
so the protocol crate does not depend on text.

**`hollow-data`** holds the configuration *types* (not the loader):
`NamespacedKey`, `BossBar`, `Title`, `PingData`, `InfoForwarding`,
`TransportType`. The optional `io-uring` feature only flips
`TransportType::is_available`.

**`hollow-world`** embeds one gzip NBT codec/tags blob per protocol generation
and exposes `Dimension`, `DimensionType`, `DimensionRegistry`. Lookups reproduce
the versioned Java behaviour the client expects during configuration/play login.

**`hollow-server`** is the process: YAML + overlay config, the tokio accept
loop, per-connection read/write pipeline, inbound dispatch, outbound packet
constructors, Velocity/Bungee forwarding, the console command set, and the
keep-alive ticker.

**`hollow`** re-exports the other crates under short paths and owns the
`hollow` binary (`cli.rs` + `main.rs`). Examples (`bench`, `login`, `ping`)
live here.

## Connection lifecycle

1. `main` builds a multi-thread tokio runtime sized from `netty.threads.workerGroup`.
2. `LimboServer::run` loads `DimensionRegistry`, pre-encodes `PacketSnapshots`
   (chunks, registry data, tags — the expensive, version-stable payloads),
   binds a `TcpListener`, and starts the keep-alive ticker (5 s) plus the
   console command task.
3. Each accepted socket becomes a connection task. The pipeline:
   - reads a length-prefixed frame,
   - optionally compresses/decompresses,
   - hands the packet to the state machine (handshake → status | login →
     configuration → play),
   - applies the traffic limiter,
   - writes outbound frames from an unbounded mpsc.
4. A panic in a connection task unwinds that task only (`panic = unwind` in
   release). The process stays up.
5. `stop` (console) or SIGINT/SIGTERM notifies every connection and exits the
   accept loop.

## Packet snapshots

Join is the only expensive moment: dimension codecs and chunk-with-light are
large. `PacketSnapshots` encodes them once per relevant version at startup and
shares the bytes across connections. After play-ready, a held player is a
keep-alive every five seconds.

## Info forwarding

`infoForwarding.type` selects the handshake plugin-message path:

| Type | Who | What Hollow checks |
|------|-----|--------------------|
| `NONE` | Direct | Offline profile from the login start packet |
| `LEGACY` | BungeeCord | Host-string suffix (`host\0ip\0uuid\0skin`) |
| `BUNGEE_GUARD` | BungeeGuard | Legacy format plus a token from `tokens` |
| `MODERN` | Velocity | Login plugin request/response, HMAC of the secret |

Secrets and tokens accept an `@path` prefix so they can live in a file (Docker
secret, SOPS) instead of `settings.yml`.

## Configuration overlays

`LimboConfig` is parsed from YAML. Before parse, two overlay lists are applied
in order: `HOLLOW_*` environment variables, then CLI flags (`--bind`, `--set`,
…). Highest wins. The same overlay machinery is what `--healthcheck` uses, so a
probe sees the same bind address as the running process.

## What Hollow does not do

No world simulation, no player-issued commands, no plugin API, no ViaVersion
layer — version support is native. If a packet is not required to log the
client in and keep the connection alive, it is not implemented.
