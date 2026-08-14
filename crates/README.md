# Crates

Hollow is a Cargo workspace. Every member lives under `crates/` and the
dependency graph is acyclic, bottom-up:

```
hollow                  umbrella library + `hollow` binary
 └── hollow-server      accept loop, pipeline, packets, config, commands
      ├── hollow-world  dimension types + embedded codec/tags
      │    ├── hollow-data
      │    └── hollow-protocol
      ├── hollow-data   shared config types
      │    └── hollow-text
      ├── hollow-text   components, MiniMessage, gson, legacy
      │    └── hollow-protocol
      └── hollow-protocol   ByteMessage, versions, registry, NBT/UUID/JSON
```

| Crate | Role |
|-------|------|
| [`hollow-protocol`](hollow-protocol) | Wire primitives: `ByteMessage`, protocol versions, packet registry, snapshots, NBT/UUID/JSON helpers. |
| [`hollow-text`](hollow-text) | Component model, colours, legacy codes, gson, MiniMessage parser/serializer. |
| [`hollow-data`](hollow-data) | Shared config types: namespaced key, boss bar, title, ping, forwarding, transport. |
| [`hollow-world`](hollow-world) | Dimension types and the embedded per-version codec/tags registry. |
| [`hollow-server`](hollow-server) | Packets, connection pipeline, accept loop, configuration, commands, forwarding. |
| [`hollow`](hollow) | Umbrella re-exports and the `hollow` binary. |

Internal crates are not published to crates.io (`publish = false`). Depend on
the workspace path, or on the `hollow` umbrella crate.

`cargo run` / `cargo build --bin hollow` from the repository root target the
`hollow` crate via `default-members`.
