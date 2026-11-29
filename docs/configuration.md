# Configuration

Hollow supports `HOLLOW_*` environment variables and CLI flags for common
settings. Use `--set` to override a dotted `config.yml` key. Precedence,
highest first:

1. **CLI flags** — `hollow --help`
2. **Environment** — `HOLLOW_*`
3. **`config.yml`** (or a leftover `settings.yml` if `config.yml` is missing)
4. **Built-in defaults** (the template in
   [`crates/hollow-server/resources/config.yml`](../crates/hollow-server/resources/config.yml))

If the config file is missing, Hollow creates it in the working directory or
at the path set by `--config` / `HOLLOW_CONFIG`. A fresh configuration directory
gets example files under `settings/menus`, `settings/holograms`, `settings/npcs`,
and `settings/scoreboard`. An existing `config.yml` or legacy `settings.yml`
uses the feature files you already have. `--healthcheck` never writes files.

## CLI

```
hollow [OPTIONS]

-c, --config <FILE>          Path to config.yml (default: ./config.yml)
    --bind <HOST:PORT>       Bind address, e.g. 0.0.0.0:25567 or [::]:25567
    --host <HOST>            Bind host/IP only ('*' = all interfaces)
-p, --port <PORT>            Bind port only
-m, --max-players <N>        Max players (0/-1 = unlimited)
    --motd <TEXT>            Server list description (MiniMessage)
    --dimension <DIM>        OVERWORLD | THE_NETHER | THE_END
    --gamemode <0-3>         0 survival, 1 creative, 2 adventure, 3 spectator
    --forwarding <TYPE>      NONE | LEGACY | MODERN | BUNGEE_GUARD
    --forwarding-secret <S>  Velocity modern-forwarding secret ('@file' ok)
    --debug-level <0-3>      Log verbosity
    --set <KEY=VALUE>        Override any config.yml key (dotted), repeatable
-h, --help
-V, --version
    --healthcheck            Probe the configured port, exit 0 (up) / 1 (down)
```

Examples:

```sh
hollow --bind 0.0.0.0:25567 --max-players 0 --motd "<rainbow>lobby"
HOLLOW_PORT=25566 HOLLOW_FORWARDING=MODERN HOLLOW_FORWARDING_SECRET=@/run/secrets/velocity hollow
hollow --set traffic.maxPacketRate=800 --set bossBar.color=PURPLE
```

## Environment map

Use `--set key.path=value` for keys without a dedicated environment variable.

| Variable | `config.yml` key | Notes |
|----------|--------------------|-------|
| `HOLLOW_CONFIG` | — | Path to the YAML file |
| `HOLLOW_BIND` | `bind.ip` + `bind.port` | `host:port`; `HOLLOW_HOST` / `HOLLOW_PORT` override either half (`*` = all interfaces) |
| `HOLLOW_MAX_PLAYERS` | `maxPlayers` | `0` or `-1` = unlimited |
| `HOLLOW_MOTD`, `HOLLOW_PING_DESCRIPTION` | `ping.description` | MiniMessage |
| `HOLLOW_VERSION_NAME` | `ping.version` | MiniMessage |
| `HOLLOW_PROTOCOL` | `ping.protocol` | `-1` = echo the client's protocol |
| `HOLLOW_PING_REPLY_TO_STATUS` | `ping.replyToStatus` | Set `false` to drop status pings silently, default `true` |
| `HOLLOW_PING_SHOW_ONLINE_PLAYER_COUNT` | `ping.showOnlinePlayerCount` | Set `false` to report `0` online players in status pings, default `true` |
| `HOLLOW_DIMENSION` | `dimension` | `OVERWORLD` / `THE_NETHER` / `THE_END` |
| `HOLLOW_GAMEMODE` | `gameMode` | `0`–`3` |
| `HOLLOW_SECURE_PROFILE` | `secureProfile` | |
| `HOLLOW_COMPACT_JOIN` | `connection.compactJoin` | Skip optional 1.20.5+ registries/tags to cut login traffic, default `false` |
| `HOLLOW_STRICT_CONFIG` | `strictConfig` | Fail startup instead of warning on unknown `config.yml` keys, default `false` |
| `HOLLOW_BRAND`, `HOLLOW_BRAND_ENABLE` | `brandName.*` | Setting the text auto-enables the section |
| `HOLLOW_JOIN_MESSAGE`, `HOLLOW_JOIN_MESSAGE_ENABLE` | `joinMessage.*` | |
| `HOLLOW_PLAYER_LIST`, `HOLLOW_PLAYER_LIST_USERNAME` | `playerList.*` | |
| `HOLLOW_HEADER`, `HOLLOW_FOOTER`, `HOLLOW_HEADER_FOOTER_ENABLE` | `headerAndFooter.*` | |
| `HOLLOW_BOSSBAR_TEXT` / `COLOR` / `DIVISION` / `HEALTH` / `ENABLE` | `bossBar.*` | |
| `HOLLOW_TITLE`, `HOLLOW_SUBTITLE`, `HOLLOW_TITLE_FADE_IN` / `STAY` / `FADE_OUT` / `ENABLE` | `title.*` | Times are in ticks |
| `HOLLOW_FORWARDING`, `HOLLOW_FORWARDING_TYPE` | `infoForwarding.type` | `NONE` / `LEGACY` / `MODERN` / `BUNGEE_GUARD` |
| `HOLLOW_FORWARDING_SECRET` | `infoForwarding.secret` | `@file` supported |
| `HOLLOW_FORWARDING_TOKENS` | `infoForwarding.tokens` | Comma or newline separated; `@file` supported |
| `HOLLOW_FLOODGATE_ENABLE` | `floodgate.enable` | Authenticate Geyser and Floodgate handshakes, default `false` |
| `HOLLOW_FLOODGATE_KEY_FILE` | `floodgate.keyFile` | Floodgate's raw `key.pem` path, relative to the config file directory or absolute |
| `HOLLOW_FLOODGATE_TRUSTED_PEERS` | `floodgate.trustedPeers` | Comma- or newline-separated proxy IP addresses or CIDR ranges (e.g. `172.20.0.0/16`) |
| `HOLLOW_FLOODGATE_USERNAME_PREFIX` | `floodgate.usernamePrefix` | Default `.` |
| `HOLLOW_FLOODGATE_REPLACE_SPACES` | `floodgate.replaceSpaces` | Replace spaces with `_`, default `true` |
| `HOLLOW_FLOODGATE_EDUCATION` | `floodgate.education` | Accept EduGeyser / EduFloodgate handshakes, default `false` |
| `HOLLOW_FLOODGATE_EDUCATION_USERNAME_PREFIX` | `floodgate.educationUsernamePrefix` | Default `+` |
| `HOLLOW_FLOODGATE_EDUCATION_UUID_LEGACY` | `floodgate.educationUuidLegacy` | Legacy EduFloodgate UUID scheme, default `false` |
| `HOLLOW_READ_TIMEOUT` | `readTimeout` | Milliseconds to enter Play, then milliseconds to receive the next complete packet. `0` disables the deadlines. |
| `HOLLOW_ACCEPT_TRANSFERS` | `acceptTransfers` | Accept incoming Minecraft transfers from 1.20.5+, default `false` |
| `HOLLOW_FETCH_PLAYER_SKINS` | `fetchPlayerSkins` | Copy Mojang's public signed skin property for direct Java connections, default `false` |
| `HOLLOW_DEBUG_LEVEL` | `debugLevel` | `0` errors … `3` debug |
| `HOLLOW_LOG_PLAYERS_IP` | `logPlayersIp` | `false` redacts addresses |
| `HOLLOW_LOG_FILE` | `logFile` | Optional daily-rotating async log file path (`hollow.log` -> `hollow-YYYY-MM-DD.log`), relative to the config file directory or absolute |
| `HOLLOW_WORKER_THREADS` | `workerThreads` | Tokio worker threads |
| `HOLLOW_TRAFFIC_ENABLE` | `traffic.enable` | |
| `HOLLOW_MAX_PACKET_SIZE` | `traffic.maxPacketSize` | |
| `HOLLOW_TRAFFIC_INTERVAL` | `traffic.interval` | Seconds |
| `HOLLOW_MAX_PACKET_RATE` | `traffic.maxPacketRate` | |
| `HOLLOW_MAX_PACKET_BYTES_RATE` | `traffic.maxPacketBytesRate` | |
| `HOLLOW_SPAWN_X` / `Y` / `Z` | `spawn.*` | |
| `HOLLOW_VIEW_DISTANCE` | `world.viewDistance` | minimum 2 |
| `HOLLOW_WORLD_BORDER_ENABLE` / `DIAMETER` / `CENTER_X` / `CENTER_Z` / `WARNING_DISTANCE` / `WARNING_TIME` | `world.border.*` | Static border from 1.8+, disabled by default |
| `HOLLOW_WORLD_PICK_ITEMS` | `world.pickItems` | Pick schematic items in creative from 1.21.4+, disabled by default |
| `HOLLOW_KEEP_ALIVE_INTERVAL` | `keepAliveInterval` | seconds (`<= 1.7.6` clients always use a 2-second keep-alive cadence) |
| `HOLLOW_COMPRESSION_THRESHOLD` | `compression.threshold` | `-1` disables |
| `HOLLOW_ACTION_BAR`, `HOLLOW_ACTION_BAR_ENABLE` | `actionBar.*` | MiniMessage + placeholders |
| `HOLLOW_SCOREBOARD_ENABLE`, `HOLLOW_SCOREBOARD_REFRESH` | `scoreboard.*` | Sidebar toggle and refresh interval (seconds) |
| `HOLLOW_SCOREBOARD_TEAMS_ENABLE` | `scoreboard-teams.enable` | TAB-compatible tab sort |
| `HOLLOW_CASE_SENSITIVE_SORTING` | `scoreboard-teams.case-sensitive-sorting` | `A–Z` then `a–z` when true |
| `HOLLOW_SEE_OTHERS` | `player.seeOthers` | Show other players in the world |
| `HOLLOW_PLAYER_REDUCED_DEBUG_INFO` | `player.reducedDebugInfo` | Limit client debug information from 1.8+, default `false` |
| `HOLLOW_COMMANDS_FLY_SPEED` | `commands.flySpeed` | Flight speed command alias, default `flyspeed` |
| `HOLLOW_COMMANDS_TRANSFER` | `commands.transfer` | Outbound transfer command alias for 1.20.5+, empty by default |
| `HOLLOW_JOIN_ITEMS_ENABLE` | `joinItems.enable` | ItemJoin-style hotbar items |

### YAML environment interpolation & unknown-key validation

`config.yml` expands `${VAR}` and `${VAR:-default}` against the process environment before parsing YAML. Use `\${VAR}` to keep a literal `${VAR}` sequence.

Unknown keys in `config.yml` log a startup warning (catching typos without breaking rolling upgrades). Set `strictConfig: true` (or `HOLLOW_STRICT_CONFIG=true`) to fail startup on any unknown key.

### Compact join (`connection.compactJoin`)

When `connection.compactJoin: true` (or `HOLLOW_COMPACT_JOIN=true`), Minecraft 1.20.5+ clients receive only the registries and tags required to enter a limbo world (skipping `banner_pattern`, `enchantment`, `enchantment_provider`, `instrument`, `jukebox_song`, `test_environment`, `test_instance`, `trim_material`, and `trim_pattern`, plus non-essential tag groups). This cuts join bandwidth significantly for empty lobbies and large login floods.

### Customizable kick messages (`messages.*`)

Every server-initiated disconnect message can be customized in MiniMessage under `messages:`:
`serverFull`, `proxyRequired`, `timedOut`, `unsupportedVersion`, `transfersDisabled`, `invalidHandshake`, `invalidUsername`, `modernForwardingVersion`, `bungeeGuardInvalid`, `velocitySecretInvalid`, `floodgateRequired`, `floodgateIdentityMismatch`, and `duplicateLogin`. Omitted keys fall back to the built-in English defaults.

Placeholders in NPC names, menu text, action bar, and action fields:
`{player}` `{username}` `{nick}` `{uuid}` `{online}` `{max}` `{ping}` `{version}` `{address}`
`{prefix}` `{suffix}` `{group}` `{weight}` (LuckPerms) plus any custom key from
`luckperms.placeholdersChannel`.

### Floodgate and EduFloodgate

Enable `floodgate.enable`, copy the bridge's `key.pem` to the path in
`floodgate.keyFile`, and list the actual upstream TCP addresses in
`floodgate.trustedPeers`. For Floodgate on Velocity or BungeeCord, enable
`send-floodgate-data` on the proxy and configure the matching player information
forwarding in Hollow. Keep the key private and restrict backend network access to the
proxy. [Floodgate setup](https://geysermc.org/wiki/floodgate/setup/)

Match `floodgate.usernamePrefix` and `floodgate.replaceSpaces` to your Floodgate
setup. Defaults are `.` and `true`. To accept Education Edition through EduGeyser
and EduFloodgate, set `floodgate.education: true` and match
`floodgate.educationUsernamePrefix`, which defaults to `+`.
`floodgate.educationUuidLegacy` selects the historical UUID scheme for existing
EduFloodgate networks. Leave it disabled when the upstream uses its default
Entra-backed UUID scheme. [EduFloodgate setup](https://edugeyser.org/wiki/geyser/education/edufloodgate/)

### Direct Java skins

Enable `fetchPlayerSkins` when `infoForwarding.type` is `NONE` to copy Mojang's
public signed `textures` property to the direct Java player's profile. This
decoration leaves Hollow's offline UUID and identity handling in place.
Hollow uses a bounded cache, and the login proceeds with the default skin if
Mojang is unavailable. When forwarding is enabled, Hollow uses the profile
supplied by the proxy.

### World schematic

`world.schematic` (or `world.schematicFile`) is a Sponge v2/v3 `.schem`. The
structure is placed at `0,0,0` and sent in version-specific chunks from 1.13.
Clients through 1.16.5 show the portion inside the legacy Y range 0–255.
Hollow sends supported block entities and calculates sky and block light.
Unknown blocks become stone.

Enable `world.border.enable` to show a static square border to Minecraft 1.8+
clients. `diameter` is measured in blocks, `centerX` and `centerZ` default to
the spawn coordinates, and the spawn must be inside the border. Crossing
the boundary returns the player to spawn.

Enable `world.pickItems` to let creative players in Minecraft 1.21.4+ pick
nearby schematic blocks that have a corresponding item ID. Hollow fills the
selected hotbar slot with a plain item and preserves configured join items.

### Commands

`commands.spawn`, `commands.fly`, and `commands.flySpeed` set the in-game
aliases. An empty alias disables that command.
`/spawn` teleports to `spawn:`. `/fly` toggles flight regardless of
`player.flying`. `/flyspeed <speed>` changes the player's flight speed for the
current connection. It accepts values from `0.0` through `1.0`. Run `/flyspeed`
without an argument to restore `player.flyingSpeed`.

Set `commands.transfer: transfer` to enable `/transfer <host> [port]` for
Minecraft 1.20.5 and later. The player’s Minecraft client opens the connection
to the specified hostname or IP address, using destination port `25565` when
the command omits the port.
`acceptTransfers` controls incoming transfers independently. A Vanilla
destination accepts transfers with `accepts-transfers=true` in
`server.properties`.

### LuckPerms

TAB prefixes come **only** from a HMAC-signed plugin message on
`luckperms.channel` (`hollow:luckperms`). Unsigned payloads (and anything a
vanilla client can send) are dropped. `luckperms.enable: true` requires
`luckperms.secret` (inline or `@file`).

Payload, UTF-8:

```
v1 \0 uuid \0 prefix \0 suffix \0 group \0 unix_ms \0 hex
v2 \0 uuid \0 prefix \0 suffix \0 group \0 weight \0 unix_ms \0 hex
```

`v2` `weight` is the LuckPerms highest-group weight (integer). `hex` is
HMAC-SHA256(secret, bytes of the payload through the last field's NUL).
The UUID must match the connected player; `unix_ms` must be within
`maxAgeMs` (default 15000) and newer than the last accepted stamp on that
connection.

Custom placeholders use `luckperms.placeholdersChannel`
(`hollow:placeholders`) with the same secret:

```
v1 \0 uuid \0 unix_ms \0 key \0 value \0 key \0 value \0 hex
```

Keys are `[A-Za-z0-9_.:-]`. `%name%` / `{name}` wrappers are stripped.
`luckperms_highest_group_weight`, `luckperms_weight`, `weight`, and
`priority` update the numeric sort weight. `prefix` / `suffix` / `group`
update TAB formatting. Any other key is a custom placeholder
(`%custom_rank%`, `{custom_rank}`).

The same body can be sent as a BungeeCord `Forward` / `ForwardToPlayer` on
`BungeeCord` / `bungeecord:main` with inner channel
`hollow:placeholders` (or `luckperms.channel`). Unsigned payloads are
dropped.

On Velocity, after sending the player to Hollow, sign and
`sendPluginMessage` from the **proxy** with the same secret. The client never
needs the channel registered.

### Tab-list sorting

`scoreboard-teams` is the TAB plugin sorting section. Players are ordered by
scoreboard team name (lexicographic, 16-character Mojang limit). Default
sorts by LuckPerms weight (high first), then name:

```yaml
scoreboard-teams:
  enable: true
  case-sensitive-sorting: true
  sorting-types:
    - "LUCKPERMS_WEIGHT"
    - "PLACEHOLDER_A_TO_Z:%player%"
```

`LUCKPERMS_WEIGHT` is `PLACEHOLDER_HIGH_TO_LOW:%luckperms_highest_group_weight%`.
Set group weights in LuckPerms and send `v2` (or the `weight` placeholder);
you do not need a manual `GROUPS:` list.

| Type | Width | Meaning |
|------|-------|---------|
| `LUCKPERMS_WEIGHT` | 3 chars | LuckPerms weight, high first |
| `GROUPS:a,b,c` | 1 char | LuckPerms primary group, first listed is highest |
| `PERMISSIONS:a,b` | 1 char | First matching node (`group`, `group.<name>`, `tab.group.<name>`) |
| `PLACEHOLDER:%x%:a,b` | 1 char | Placeholder output vs a predefined list |
| `PLACEHOLDER_A_TO_Z:%player%` | rest | Alphabetical |
| `PLACEHOLDER_Z_TO_A:%player%` | rest | Reverse alphabetical |
| `PLACEHOLDER_LOW_TO_HIGH:%ping%` | 3 chars | Numeric ascending |
| `PLACEHOLDER_HIGH_TO_LOW:%ping%` | 3 chars | Numeric descending |

`vip1|vip2` in a list shares a priority. `case-sensitive-sorting: false` sorts
`Aa–Zz` instead of `A–Z` then `a–z`. Placeholders accept TAB `%name%` or
Hollow `{name}`: `player`, `group`, `prefix`, `suffix`, `ping`, `online`,
`uuid`, `version`, `weight`, plus any key sent on
`placeholdersChannel`. With `playerList.self: true`, other online players are
listed so the order is visible.

`HOLLOW_SCOREBOARD_TEAMS_ENABLE` / `HOLLOW_CASE_SENSITIVE_SORTING` override
the flags.

### Other players

`player.seeOthers` (default `true`, `HOLLOW_SEE_OTHERS`) spawns every other
online player as an entity so they can be seen walking and looking around.
Tab listing is still controlled by `playerList.self`.

### Join items (ItemJoin)

`joinItems` (alias `hotbar`) puts items in the player inventory on join:

```yaml
joinItems:
  enable: true
  locked: true
  items:
    - slot: 0
      material: compass
      name: "<green>Servers"
      lore:
        - "<gray>Click"
      onClick:
        type: open_menu
        menu: servers
```

Slots use Bukkit / ItemJoin numbers: `0–8` hotbar, `9–35` main, `36–39`
armor, `40` offhand. Right-click, inventory click, and drop run `onClick`
(same actions as menus). `locked: true` puts the items back if they are
moved or dropped. Spectator (`gameMode: 3`) hides the hotbar — use
adventure or survival to click items.

`HOLLOW_JOIN_ITEMS_ENABLE` toggles the section.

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

Modern Display fields (on the hologram or inside `modern:`) map to
[entity metadata](https://kennytv.eu/entity-data/) for `text_display` /
`item_display`:

| Key | Meaning |
|-----|---------|
| `shadow` | Text drop-shadow (`true`/`false`). A number is `shadowRadius` instead. |
| `textShadow` | Same as boolean `shadow`. |
| `seeThrough` | Draw through blocks. |
| `alignment` | `left` / `center` / `right`. |
| `opacity` | 0–255, or 0.0–1.0. |
| `lineWidth` | Wrap width in pixels (default `200`). |
| `background` | ARGB int or `#aarrggbb`. |
| `defaultBackground` | Force the vanilla background flag. |
| `billboard` | `fixed` / `vertical` / `horizontal` / `center`. |
| `scale` | Uniform number or `[x, y, z]`. |
| `translation` | Extra offset `[x, y, z]`. |
| `rotation` | Euler degrees `[x, y, z]` (or a yaw number). |
| `leftRotation` / `rightRotation` | Quaternion `[x, y, z, w]`. |
| `viewRange` | Client view multiplier (default `1`). |
| `shadowRadius` / `shadowStrength` | Ground blob shadow. |
| `width` / `height` | Client culling / interaction box. |
| `brightness` | `-1`, `0`–`15` (both lights), or `{block, sky}`. |
| `glowColor` | Outline tint, int or `#rrggbb`. |
| `itemDisplay` | Item transform: `none`, `gui`, `ground`, `head`, `fixed`, … |

## Feature files

Lobby content is one YAML file per object:

| Folder | File | Role |
|--------|------|------|
| `settings/menus/` | `servers.yml` | Chest menu (`id` or filename; `open_menu` uses that name) |
| `settings/holograms/` | `welcome.yml` | One hologram (`auto` / `text_display` / `item_display` / `armor_stand`) |
| `settings/npcs/` | `play.yml` | One clickable fake player |
| `settings/scoreboard/` | `scoreboards.yml` | Sidebar variants in one file (first matching `display-condition` wins) |

Inline `npcs:`, `holograms:`, `menus:` and `scoreboard.scoreboards:` in
`config.yml` are still merged; a file with the same `id` wins.

Scoreboard lines use TAB syntax: `text`, `text||right` (1.20.3+ number
format), `text||right||score`, `text||||score`. `/sb` toggles the sidebar
(override with `scoreboard.toggleCommand`). Placeholders: `{player}`
`{online}` `{max}` `{ping}` `{group}` `{date}` `{time}` `{version}` and
TAB-style `%player%` / `%online%` / `%player-version-id%`.

## `config.yml` reference

The template is commented in place. Highlights:

- **`bind`** — `ip` empty/`localhost` plus `port`. Prefer `--bind` / `HOLLOW_BIND`
  in containers (`0.0.0.0:25567`).
- **`maxPlayers`** — `100` by default; `0` or `-1` is unlimited.
- **`ping`** — MOTD, version name, static protocol (`-1` = match the client).
- **`dimension`** — which sky/fog the client renders. No world is simulated.
- **`gameMode`** — `3` (spectator) hides the HUD; good for a waiting room.
- **`infoForwarding`** — see the architecture note. `secret` and `tokens`
  accept `@relative/or/absolute/path`.
- **`logFile`** appends messages at `debugLevel` to a file alongside console
  output. Omit it or set it to an empty string for console-only logging.
  The parent directory must exist. Hollow reports file errors on stderr and
  continues logging to the console.
- **`workerThreads`** — Tokio runtime threads. Tokio already uses the OS
  reactor (epoll / kqueue / IOCP); there is no Netty transport to pick.
- **`traffic`** — per-connection packet and byte rate limits, measured over
  `interval` seconds. Disable only if you trust every client.

## Health check

`hollow --healthcheck` loads the same config/env (without writing
`config.yml`), connects to the bind port (loopback if the bind is
unspecified), and exits `0` or `1`. The Docker image wires this into
`HEALTHCHECK` automatically.
