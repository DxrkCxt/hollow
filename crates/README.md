# Crates

Hollow is a Cargo workspace. Every member lives under `crates/` and the
dependency graph is acyclic, bottom-up:

```
hollow                  umbrella library + `hollow` binary
 └── hollow-server      accept loop, pipeline, play features, config
      ├── hollow-world  dimension types, schematic worlds, embedded codec/tags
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
| [`hollow-protocol`](hollow-protocol) | Wire primitives: `ByteMessage`, protocol versions (1.7.2–26.3), packet registry, snapshots, NBT/UUID/JSON, entity metadata. |
| [`hollow-text`](hollow-text) | Component model, colours, legacy codes, gson, MiniMessage parser/serializer. |
| [`hollow-data`](hollow-data) | Shared config types: namespaced key, boss bar, title, ping, forwarding, NPC, hologram, menu, join item, scoreboard, click action, LuckPerms / TAB settings. |
| [`hollow-world`](hollow-world) | Dimension types, Sponge schematic loader, embedded per-version codec/tags and item-id tables. |
| [`hollow-server`](hollow-server) | Packets, connection pipeline, play-state features, accept loop, configuration, console commands, forwarding. |
| [`hollow`](hollow) | Umbrella re-exports and the `hollow` binary. |

## hollow-server layout

```
src/
  configuration/   YAML → HollowConfig (overlays, world-feature parsers)
  connection/      pipeline, handshake/login/config, profile, snapshots
  packets/         outbound constructors + inbound decode (wire only)
  play/            play-state behaviour
    actions.rs     ClickAction executor
    commands.rs    /spawn /fly /sb
    luckperms.rs   HMAC-signed prefix / weight / placeholders
    scoreboard.rs  TAB-compatible sidebar
    tab_sort.rs    TAB-compatible tab-list team names
    world/         NPCs, holograms, menus, join items, other players
  server/          accept loop, roster, console
```

`connection` talks to `play` through `on_enter` / `on_leave` / `on_*` inbound
handlers. `packets/play` is not the same as `play/`: the former writes bytes,
the latter decides when.

All crates are used through workspace paths (`publish = false`). The `hollow`
umbrella crate re-exports the other workspace crates.

`cargo run` / `cargo build --bin hollow` from the repository root target the
`hollow` crate via `default-members`.
