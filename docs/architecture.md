# Architecture

Hollow is a Cargo workspace of six crates under [`crates/`](../crates/README.md).
The graph is acyclic: protocol and text sit at the bottom, the binary at the top.

```
                    ┌─────────────┐
                    │   hollow    │  binary + umbrella re-exports
                    └──────┬──────┘
                           │
                    ┌──────▼──────┐
                    │hollow-server│  accept loop, pipeline, play features, config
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
number (1.7.2 → 26.3). The per-(state, version) packet-id registry lives next
to it. Helpers cover NBT (including gzip Java compounds), UUID, JSON
detection, and entity-metadata writing. Nothing above this crate needs to know
how a varint is written.

**`hollow-text`** is the chat stack: component model, named/RGB colours with
pre-1.16 downsampling, four gson profiles, legacy `&`/`§` codes, and a
MiniMessage parser/serializer. `write_component` picks NBT (≥ 1.20.3) or JSON
so the protocol crate does not depend on text.

**`hollow-data`** holds the configuration *types* (not the loader):
`NamespacedKey`, `BossBar`, `Title`, `PingData`, `InfoForwarding`,
`ClickAction`, `Npc`, `Hologram`, `Menu`, `JoinItem`,
`LuckPermsSettings`, `ScoreboardTeamsSettings`, `ScoreboardSettings`, `ProfileProperty`.

**`hollow-world`** embeds one gzip NBT codec/tags blob per protocol generation
and exposes `Dimension`, `DimensionType`, `DimensionRegistry`. It also loads
Sponge v2/v3 schematics (`SchematicWorld`) through a per-version block palette
and item protocol IDs (`item_id`). Registry blobs and palettes are decoded on
first use. The 26.3 data is generated using the released Mojang server's
registries, block states and tag serializers.

**`hollow-server`** is the process. Internally it is split by role:

| Module | Role |
|--------|------|
| `configuration/` | YAML load, env/CLI overlays, typed `HollowConfig` |
| `connection/` | Per-socket pipeline, profile, traffic limiter, handshake/login/config |
| `packets/` | Outbound constructors and inbound decode (`packets/play` is the wire) |
| `play/` | Play-state behaviour: tab, scoreboard, LuckPerms, commands, world entities, actions |
| `server/` | Accept loop, connection roster, console commands, keep-alive ticker |
| `forwarding` | Velocity / Bungee / BungeeGuard handshake checks |
| `placeholders` | `{player}` / `{online}` / signed custom keys |

**`hollow`** re-exports the other crates under short paths and owns the
`hollow` binary (`cli.rs` + `main.rs`). Examples (`bench`, `login`, `ping`)
live here.

## hollow-server layers

Connection code talks to `play` through a small facade. It does not import
NPC, hologram, menu, or tab internals.

```
pipeline ──► packet_handler ──► play::on_* ──► play/{tab_sort,scoreboard,luckperms,commands,world}
     │                              │
     │                              └── play::on_enter / on_leave
     ▼
packets::play::*   (bytes on the wire)
```

- `play::on_enter` sends world features before publishing the connection to
  TAB and visibility updates from other players.
- `play::on_leave` runs before the connection is dropped from the roster.
- Inbound play packets (`ChatCommand`, `InteractEntity`, `ClickWindow`,
  movement, plugin messages, …) go through `play::on_command`,
  `play::on_interact`, `play::on_plugin_message`, and the rest.

`configuration/` only parses YAML. World-feature parsers live in
`configuration/world.rs`; overlays in `configuration/overlay.rs`. LuckPerms
and tab-sort *settings* are `hollow-data` types on `HollowConfig`; HMAC verify
and team-name construction stay in `play/`. Parsed tab types are cached on
`HollowServer`.

## Connection lifecycle

1. The CLI loads configuration and builds a multi-thread Tokio runtime sized
   from `workerThreads`.
2. `hollow_server::run` initializes the server and packet snapshots, binds a
   `TcpListener` and starts KeepAlive (`keepAliveInterval`, default 15 s) plus
   the console command task.
3. Each accepted socket becomes a connection task. The pipeline:
   - limits pending sessions and enforces the deadline for entering Play,
   - reads a bounded length-prefixed frame and applies the traffic limiter,
   - validates and decodes compressed frames when negotiated,
   - hands packets to the handshake, status, login, Configuration and Play states,
   - drains a bounded outbound queue and batches writes to the socket.
4. A panic in a connection task unwinds that task only (`panic = unwind` in
   release). The process stays up.
5. `stop` (console) or SIGINT/SIGTERM notifies every connection and exits the
   accept loop.

## Packet snapshots

The first connection for a version prepares the grouped, framed Play packets.
Per-player packets such as the spawn teleport and personalized TAB entry are
sent between the groups in protocol order. Each negotiated registry variant
and its tags are prepared on first use. Later clients share the immutable wire
bytes, including zlib output. A held player receives KeepAlive and updates from
its enabled Play features.

Minecraft 1.21 and 1.21.1 share protocol 767 and identical vanilla registry data.
Hollow advertises both exact `minecraft:core` pack versions. When a 1.21 or
1.21.1 client confirms its pack, the server sends each registry entry ID and
lets the client load its NBT locally. Clients with an empty or unexpected
response receive the full NBT. All clients receive Update Tags. Supported
versions from 1.21.5 also reuse known registry data. Display hologram metadata
follows the protocol version.

The packet-rate limiter keeps one occupied time bucket inline. It allocates a
small queue for up to eight occupied buckets and expands to a ring for denser
traffic. The TCP writer constructs vectored I/O slices while polling the socket
and keeps only partially sent frame cursors between polls.

## Info forwarding

`infoForwarding.type` selects the handshake plugin-message path:

| Type | Who | What Hollow checks |
|------|-----|--------------------|
| `NONE` | Direct | Offline profile from the login start packet |
| `LEGACY` | BungeeCord | Host-string suffix (`host\0ip\0uuid\0skin`) |
| `BUNGEE_GUARD` | BungeeGuard | Legacy format plus a token from `tokens` |
| `MODERN` | Velocity | Login plugin request/response, HMAC of the secret |

Secrets and tokens accept an `@path` prefix so they can live in a file (Docker
secret, SOPS) instead of `config.yml`.

LuckPerms prefixes, weights, and custom placeholders arrive only as
HMAC-signed plugin messages from the proxy. A vanilla client on the same
channel cannot spoof rank or tab order. See [configuration](configuration.md).

## Configuration overlays

`HollowConfig` is parsed from YAML. Before parse, two overlay lists are applied
in order: `HOLLOW_*` environment variables, then CLI flags (`--bind`, `--set`,
…). Highest wins. The same overlay machinery is what `--healthcheck` uses, so a
probe sees the same bind address as the running process.

## World behaviour

Hollow implements protocol support directly. NPCs, holograms, menus, join
items, player visibility, TAB sorting and creative block picking use packets
and the server's configured world state.
