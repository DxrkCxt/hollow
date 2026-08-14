# Configuration

Hollow can be configured entirely without touching `settings.yml`. Every key is
exposed as a `HOLLOW_*` environment variable; the common ones are also CLI
flags. Precedence, highest first:

1. **CLI flags** — `hollow --help`
2. **Environment** — `HOLLOW_*`
3. **`settings.yml`**
4. **Built-in defaults** (the template in
   [`crates/hollow-server/resources/settings.yml`](../crates/hollow-server/resources/settings.yml))

On first start a default `settings.yml` is written next to the working
directory (or to `--config` / `HOLLOW_CONFIG`). `--healthcheck` never writes
that file.

## CLI

```
hollow [OPTIONS]

-c, --config <FILE>          Path to settings.yml (default: ./settings.yml)
    --bind <HOST:PORT>       Bind address, e.g. 0.0.0.0:25565 or [::]:25565
    --host <HOST>            Bind host/IP only ('*' = all interfaces)
-p, --port <PORT>            Bind port only
-m, --max-players <N>        Max players (0/-1 = unlimited)
    --motd <TEXT>            Server list description (MiniMessage)
    --dimension <DIM>        OVERWORLD | THE_NETHER | THE_END
    --gamemode <0-3>         0 survival, 1 creative, 2 adventure, 3 spectator
    --forwarding <TYPE>      NONE | LEGACY | MODERN | BUNGEE_GUARD
    --forwarding-secret <S>  Velocity modern-forwarding secret ('@file' ok)
    --debug-level <0-3>      Log verbosity
    --set <KEY=VALUE>        Override any settings.yml key (dotted), repeatable
-h, --help
-V, --version
    --healthcheck            Probe the configured port, exit 0 (up) / 1 (down)
```

Examples:

```sh
hollow --bind 0.0.0.0:25565 --max-players 0 --motd "<rainbow>lobby"
HOLLOW_PORT=25566 HOLLOW_FORWARDING=MODERN HOLLOW_FORWARDING_SECRET=@/run/secrets/velocity hollow
hollow --set traffic.maxPacketRate=800 --set bossBar.color=PURPLE
```

## Environment map

Anything not listed is still reachable as `HOLLOW_<UPPER_SNAKE>` matching the
YAML path (`headerAndFooter.header` → `HOLLOW_HEADER_AND_FOOTER_HEADER`) or
via `--set`.

| Variable | `settings.yml` key | Notes |
|----------|--------------------|-------|
| `HOLLOW_CONFIG` | — | Path to the YAML file |
| `HOLLOW_BIND` | `bind.ip` + `bind.port` | `host:port`; `HOLLOW_HOST` / `HOLLOW_PORT` override either half (`*` = all interfaces) |
| `HOLLOW_MAX_PLAYERS` | `maxPlayers` | `0` or `-1` = unlimited |
| `HOLLOW_MOTD` | `ping.description` | MiniMessage |
| `HOLLOW_VERSION_NAME` | `ping.version` | MiniMessage |
| `HOLLOW_PROTOCOL` | `ping.protocol` | `-1` = echo the client's protocol |
| `HOLLOW_DIMENSION` | `dimension` | `OVERWORLD` / `THE_NETHER` / `THE_END` |
| `HOLLOW_GAMEMODE` | `gameMode` | `0`–`3` |
| `HOLLOW_SECURE_PROFILE` | `secureProfile` | |
| `HOLLOW_BRAND`, `HOLLOW_BRAND_ENABLE` | `brandName.*` | Setting the text auto-enables the section |
| `HOLLOW_JOIN_MESSAGE`, `HOLLOW_JOIN_MESSAGE_ENABLE` | `joinMessage.*` | |
| `HOLLOW_PLAYER_LIST`, `HOLLOW_PLAYER_LIST_USERNAME` | `playerList.*` | |
| `HOLLOW_HEADER`, `HOLLOW_FOOTER`, `HOLLOW_HEADER_FOOTER_ENABLE` | `headerAndFooter.*` | |
| `HOLLOW_BOSSBAR_TEXT` / `COLOR` / `DIVISION` / `HEALTH` / `ENABLE` | `bossBar.*` | |
| `HOLLOW_TITLE`, `HOLLOW_SUBTITLE`, `HOLLOW_TITLE_FADE_IN` / `STAY` / `FADE_OUT` / `ENABLE` | `title.*` | Times are in ticks |
| `HOLLOW_FORWARDING`, `HOLLOW_FORWARDING_TYPE` | `infoForwarding.type` | `NONE` / `LEGACY` / `MODERN` / `BUNGEE_GUARD` |
| `HOLLOW_FORWARDING_SECRET` | `infoForwarding.secret` | `@file` supported |
| `HOLLOW_FORWARDING_TOKENS` | `infoForwarding.tokens` | Comma or newline separated; `@file` supported |
| `HOLLOW_READ_TIMEOUT` | `readTimeout` | Milliseconds |
| `HOLLOW_DEBUG_LEVEL` | `debugLevel` | `0` errors … `3` debug |
| `HOLLOW_LOG_PLAYERS_IP` | `logPlayersIp` | `false` redacts addresses |
| `HOLLOW_TRANSPORT_TYPE` | `netty.transportType` | `NIO` / `EPOLL` / `KQUEUE` / `IO_URING` |
| `HOLLOW_WORKER_THREADS` | `netty.threads.workerGroup` | |
| `HOLLOW_TRAFFIC_ENABLE` | `traffic.enable` | |
| `HOLLOW_MAX_PACKET_SIZE` | `traffic.maxPacketSize` | |
| `HOLLOW_TRAFFIC_INTERVAL` | `traffic.interval` | Seconds |
| `HOLLOW_MAX_PACKET_RATE` | `traffic.maxPacketRate` | |
| `HOLLOW_MAX_PACKET_BYTES_RATE` | `traffic.maxPacketBytesRate` | |
| `HOLLOW_SPAWN_X` / `Y` / `Z` | `spawn.*` | |
| `HOLLOW_VIEW_DISTANCE` | `world.viewDistance` | minimum 2 |
| `HOLLOW_KEEP_ALIVE_INTERVAL` | `keepAliveInterval` | seconds |
| `HOLLOW_COMPRESSION_THRESHOLD` | `compression.threshold` | `-1` disables |
| `HOLLOW_ACTION_BAR` | `actionBar.text` | MiniMessage + placeholders |

Placeholders in NPC names, menu text, action bar, and action fields:
`{player}` `{username}` `{nick}` `{uuid}` `{online}` `{max}` `{ping}` `{version}` `{address}`.

NPC / menu actions (`onClick.type`):

| Type | Extra keys | Effect |
|------|------------|--------|
| `send_server` | `server` | BungeeCord `Connect` (also `bungeecord:main` on 1.13+) |
| `open_menu` | `menu` | Open a chest menu from `menus:` |
| `message` | `text` | Chat message |
| `close` | — | Close the open menu |
| `custom` | `name`, optional `channel`, `data` | Plugin message (default channel `hollow:action`) |

### Holograms

`holograms:` is a list. `type`:

- `auto` — one block, two presentations. 1.19.4+ uses `modern` (default
  `text_display`, or `item_display` if only `item` is set). Older clients use
  `legacy` (default `armor_stand`). Shared `x`/`z`/`lines` apply unless a
  variant overrides them. `modern` / `legacy` may be a type string or a map.
- `text_display` — 1.19.4+ display; falls back to stands if `legacy` is omitted
- `item_display` — floating item on 1.19.4+
- `armor_stand` — stands on every version from 1.8

Lines are MiniMessage and take the same placeholders as menus.

## `settings.yml` reference

The template is commented in place. Highlights:

- **`bind`** — `ip` empty/`localhost` plus `port`. Prefer `--bind` / `HOLLOW_BIND`
  in containers (`0.0.0.0:25565`).
- **`maxPlayers`** — `100` by default; `0` or `-1` is unlimited.
- **`ping`** — MOTD, version name, static protocol (`-1` = match the client).
- **`dimension`** — which sky/fog the client renders. No world is simulated.
- **`gameMode`** — `3` (spectator) hides the HUD; good for a waiting room.
- **`infoForwarding`** — see the architecture note. `secret` and `tokens`
  accept `@relative/or/absolute/path`.
- **`netty.transportType`** — `EPOLL` / `KQUEUE` / `IO_URING` fall back to
  `NIO` when the OS (or the `io-uring` feature) cannot provide them.
- **`traffic`** — per-connection packet and byte rate limits, measured over
  `interval` seconds. Disable only if you trust every client.

## Health check

`hollow --healthcheck` loads the same config/env (without writing
`settings.yml`), connects to the bind port (loopback if the bind is
unspecified), and exits `0` or `1`. The Docker image wires this into
`HEALTHCHECK` automatically.
