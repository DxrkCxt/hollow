# Hollow Runtime Quality Design

**Date:** 2026-08-15

**Status:** Approved in chat; pending written-spec review

## Objective

Improve Hollow's runtime architecture, code quality, and performance while preserving the
configuration formats and native Minecraft protocol support from 1.7.2 through 26.2. Internal
Rust APIs may change. A refactor is accepted only when tests demonstrate unchanged wire output
and user-visible behaviour, except for explicitly documented correctness fixes.

## Baseline

The current workspace has a clean `cargo clippy --workspace --all-targets -- -D warnings` run and
178 passing tests. `cargo fmt --all -- --check` reports one formatting difference in
`hollow-world/src/dimension_registry.rs`. The crate dependency graph is acyclic and already
separates protocol, text, data, world, server, and binary responsibilities well.

The audit identified these concrete issues:

- Static packet snapshots still copy their complete bodies into a new `ByteMessage` and then into
  a new outbound `Vec` for each connection. A 26.2 void chunk is approximately 74 KiB and a join
  sends 25 chunks, making this the dominant avoidable join-path copying.
- Every outbound packet locks connection state and performs hash-map registry lookups. Dynamic
  broadcasts also encode the same logical packet separately for every viewer.
- Per-connection writers use an unbounded channel, so a slow client can retain an unbounded amount
  of encoded data.
- The socket is shared through `Arc<TcpStream>` and a custom write adapter even though Tokio
  provides owned read and write halves.
- `Connections::all_shared` allocates a `Vec` and clones every player `Arc` for keep-alive,
  scoreboard, join/quit, and movement broadcasts. Movement can execute up to 25 times per second
  per moving player.
- Connections are keyed only by UUID. A delayed disconnect from an old session can remove a newer
  session that reused the same UUID.
- Player/profile/placeholder data is independently cloned in `ClientConnection`, scoreboard,
  TAB sorting, and visibility code.
- Scoreboard refresh reparses configured lines and repeatedly translates `%token%` syntax on every
  refresh for every visible line and player. Placeholder expansion also computes date/time and
  formats numeric values even when the input does not reference them.
- `peek_varint`, viewer predicates, player-info construction, and placeholder context construction
  are duplicated.
- `PacketSnapshots` contains three initialized fields that are never read:
  `packet_login_success`, `packet_player_pos_and_look`, and
  `packet_player_pos_and_look_legacy`.
- Several packet implementations are exported but have no runtime caller. They require an explicit
  API-versus-dead-code decision rather than being removed solely because the binary does not use
  them.

## Constraints

- Preserve native protocol support for every `Version` from 1.7.2 through 26.2.
- Preserve `config.yml`, legacy `settings.yml`, environment-variable, CLI, and feature-file formats.
- Preserve Velocity, BungeeCord, BungeeGuard, and direct connection behaviour.
- Do not add a ViaVersion dependency or a simulated game-world subsystem.
- Do not hold synchronous locks across `.await` points.
- Do not use unsafe Rust.
- Keep changes staged so every task has an independently passing test suite.
- Treat the current dirty worktree as the baseline and do not revert unrelated user changes.

## Chosen Approach

Use a staged internal runtime refactor. This provides most of the performance and maintainability
benefit without replacing the working protocol implementation. A cosmetic-only cleanup would not
address large packet copies or unbounded memory, while a complete table-driven protocol rewrite
would create excessive compatibility risk.

## Target Architecture

### Protocol and encoding

`hollow-protocol` remains the wire-format authority. `PacketOut` continues to encode dynamic packet
bodies, while an immutable version-indexed representation exposes already encoded snapshot bodies.
The version index must be an O(1) operation generated alongside the `Version` enum rather than a
linear search or a hash-map lookup.

The server introduces a prepared-frame type backed by `bytes::Bytes`. During startup,
`PacketSnapshots` prepares complete frames for their known protocol state, every supported version,
and the server's fixed compression threshold and level. Preparation includes the packet ID,
compression wrapper, and outer length prefix. Identical encoded frames are deduplicated by exact byte
content.

Sending a prepared frame clones only the `Bytes` reference. Dynamic packets still use `PacketOut`,
but framing returns `Bytes` and shares the same framing implementation as snapshot preparation.
Tests compare the old body-plus-frame path with the prepared path before the old path is removed.

### Transport

The accepted `TcpStream` is converted into Tokio owned read and write halves. The reader owns frame
assembly and inbound decoding. The writer owns outbound batching and socket shutdown. The custom
`WriteHandle` is removed.

Outbound messages use an explicit enum instead of an empty `Vec` sentinel:

```rust
enum Outbound {
    Frame(bytes::Bytes),
    Close,
}
```

Each connection uses a bounded Tokio MPSC channel with capacity 128. A join currently emits fewer
than 128 frames, including its 25 chunks, so a healthy client can complete the join without
backpressure. `try_send` keeps synchronous play handlers non-async. If the channel is full, Hollow
marks and signals that connection as closed; it never blocks a server worker or grows memory without
a bound.

The writer coalesces queued small frames into a buffer capped at 64 KiB before one socket write.
Frames at least 64 KiB are written directly so cached chunks are not copied into the batch buffer.
A shared close signal makes reader failure, writer failure, queue overflow, explicit disconnect, and
server shutdown converge on the same idempotent connection teardown path.

The configured maximum frame size is combined with the 16 MiB hard cap immediately after decoding
the length VarInt. A frame that exceeds the effective limit is rejected before its body is buffered.
Malformed VarInts, compression failures, and packet decode failures propagate as typed errors to the
connection loop. They close only the offending connection and include the protocol state, version,
packet ID when known, and reason in debug logging.

### Session state

Connection state is divided by mutation pattern:

- Protocol state contains atomic encode state, decode state, version ordinal, compression settings,
  connection activity, and keep-alive counters.
- Identity/profile data is read-dominant and stored behind an `RwLock`.
- Pose remains independent because movement updates are frequent.
- UI state groups menu, TAB team, and scoreboard visibility fields behind a focused lock or atomics
  where the values are primitive.

`State` and `Version` receive explicit integer representations and checked conversions for atomic
storage. No unsafe enum transmutation is permitted. Acquire/release ordering is used only for the
close signal; counters and immutable-after-login protocol values use relaxed ordering with the
invariant documented beside the fields.

### Connection roster

`Connections` uses the unique connection ID as its ownership key. A UUID lookup is a secondary
index whose value includes the connection ID, preventing an old session from removing a replacement
session. The newest authenticated session wins: inserting it atomically replaces the UUID index and
signals the older session to close. The older session remains addressable by connection ID only until
its teardown finishes. Removal succeeds only when both the UUID and connection ID still match, so
that teardown cannot remove the replacement session.

Mutations rebuild an immutable `Arc<[Arc<ConnShared>]>` roster snapshot. Join and leave are rare
compared with keep-alive, scoreboard, and movement reads, so this moves O(n) cloning to mutations.
Readers clone one roster `Arc` and iterate without allocating a `Vec` or holding the roster mutation
lock while sending packets.

Broadcast helpers filter connected Play viewers in one place. For version-dependent packets, they
group recipients by `Version`, build the correct logical variant once per populated version, frame
it once, and enqueue the resulting `Bytes` for each recipient. The helper must not be used when a
packet contains recipient-specific data.

### Player context and play features

A single immutable player context is constructed from one profile read and primitive session
loads. It supplies placeholder expansion, TAB sorting, player-info creation, and scoreboard
selection. Callers borrow strings and the extras map while the context is local; independent deep
copies are made only when an outbound packet must own the data after the profile guard is released.

Real-player `PacketPlayerInfo` construction is centralized. NPC construction remains separate
because NPC listing and skin semantics differ. The central constructor receives an explicit game
mode, preventing accidental spectator defaults. NPCs use Adventure mode so the client renders the
full model; player model customization metadata is handled separately from game mode.

Shared viewer predicates and VarInt peeking have one implementation each. Module visibility is
narrowed to `pub(crate)` or private unless an item is part of the deliberate workspace API.

### Prepared scoreboard

Configuration types in `hollow-data` remain serialization-focused. At server startup they are
compiled into internal prepared boards containing parsed line structure and compiled display
conditions. Runtime refresh evaluates dynamic values but does not reparse static syntax.

Placeholder expansion accepts both `{token}` and the supported `%token%` aliases in one scan. It
formats numeric values and computes UTC date/time lazily only if a matching token occurs. Unknown
tokens remain byte-for-byte unchanged. Static strings without tokens return through a cheap path.

Scoreboard refresh records the last rendered board, title, and line representations for each
connection. It sends only changed objective/team/score packets and removes stale lines. This change
must retain the existing 15-line limit and every version-specific legacy split and modern number
format.

## Dead Code and Duplication Policy

Code is removed only when all workspace references and the intended public API have been checked.
The three unread `PacketSnapshots` fields and their construction are removed. The duplicate
`peek_varint`, placeholder builders, viewer predicates, and real-player info builders are replaced
by the shared abstractions described above.

Public packet types with no binary caller are not automatically dead: Hollow also exposes a Rust
library. Each such type is either retained with a test and documented API purpose or removed in a
documented internal API cleanup. `#[allow(dead_code)]` is removed when the unreachable NBT type
branch can be deleted without changing JSON-to-NBT output.

Large declarative files such as the packet registry and MiniMessage parser are not split merely to
reduce line count. They are changed only when doing so improves lookup cost, generation safety, or
testability.

## Correctness Strategy

Before replacing an encoding path, tests capture its output. The following coverage is required:

- Byte-for-byte prepared-frame equivalence for every supported `Version`, with compression disabled,
  below threshold, and above threshold.
- Packet snapshot deduplication and absent-version behaviour.
- Login/configuration/play transition ordering, including the split encoder and decoder states used
  from 1.20.2 onward.
- Bounded queue normal join capacity, overflow isolation, writer failure cancellation, and
  idempotent close.
- Duplicate UUID replacement followed by delayed removal of the old connection.
- Viewer broadcast grouping that proves one encoded frame per populated version and excludes the
  subject connection.
- Scoreboard prepared-versus-current output parity for legacy, modern, hidden lines, conditions,
  `%token%`, `{token}`, stale-line removal, and unchanged refresh.
- NPC player-info tests asserting non-spectator game mode and full-skin-layer metadata separately.
- Protocol boundary tests at every encoding transition touched by a refactor, not merely the newest
  release.

Every implementation task ends with targeted tests. The final gate is:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --release --workspace
```

The bundled load generator is run against release binaries before and after the performance changes.
A 1,000-player run is the mandatory local regression gate; a 10,000-player, 60-second hold run is
used when the host's ephemeral-port capacity permits it. Report join throughput, play-ready latency,
RSS, held-connection CPU, and bytes sent. Correctness failures block the optimization regardless of
benchmark improvement.

## Implementation Sequence

1. Add regression tests and remove proven dead fields and duplicate utilities.
2. Introduce explicit `Outbound`, bounded queues, owned socket halves, and unified cancellation.
3. Add version-indexed snapshot bodies and prepared frames, then switch static join/configuration
   traffic to reference-counted bytes.
4. Replace UUID-only roster ownership and add immutable roster snapshots and broadcast helpers.
5. Introduce the shared player context and central player-info construction.
6. Compile scoreboard configuration and add differential refresh.
7. Narrow module visibility, update architectural documentation, run all correctness gates, and
   record before/after release benchmark results.

Each step is independently testable and may be reverted without requiring a configuration migration.

## Architectural Assessment

The current crate graph and separation of protocol/text/data/world/server are strong. The main
weakness is inside `hollow-server`, where transport, session state, encoding, roster ownership, and
play feature data access are coupled through a large public `ConnShared`. The current architecture is
approximately 7/10: fundamentally sound, but with avoidable shared-state exposure and hot-path
copying.

After this design, responsibilities have explicit interfaces, slow clients have bounded impact,
static protocol data is immutable and shared, and play features consume a single player view. The
expected architectural quality is approximately 8.5/10 without taking on the compatibility risk of
a protocol rewrite.
