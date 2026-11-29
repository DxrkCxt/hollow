// SPDX-License-Identifier: GPL-3.0-only

//! Loads and validates `config.yml` (or a legacy `settings.yml`).
//!
//! YAML is read into a `serde_norway::Value` tree, overlays (env / CLI) are
//! applied, then each field is extracted with the same validation as the
//! embedded default template. A missing file is written from that template
//! unless the load is read-only (`--healthcheck`).

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

use hollow_data::{
    BossBar, BossBarColor, BossBarDivision, ForwardingType, Hologram, InfoForwarding, JoinItems,
    LuckPermsSettings, Menu, Npc, PingData, ScoreboardSettings, ScoreboardTeamsSettings, Title,
};
use hollow_text::Component;
use hollow_world::DimensionType;

use super::bootstrap;
use super::error::ConfigError;
use super::features::{merge_holograms, merge_menus, merge_npcs, parse_scoreboard_settings};
use super::floodgate::{FloodgateSettings, parse_floodgate};
use super::overlay::Overlay;
use super::settings::{
    KickMessages, PlayerSettings, PresentationSettings, SpawnSettings, TrafficSettings,
    WorldBorderSettings, WorldSettings,
};
use super::validate;
use super::world::{parse_holograms, parse_join_items, parse_menus, parse_npcs};
use super::yaml::{
    get_bool, get_f32, get_f64, get_i32, get_i64, get_str, get_string, get_string_list, nav,
};

const DEFAULT_SETTINGS: &str = include_str!("../../resources/config.yml");

/// Typed `config.yml`. Grouped sections keep related knobs together.
pub struct HollowConfig {
    pub address: SocketAddr,
    pub max_players: i32,
    pub ping_data: PingData,
    pub dimension_type: DimensionType,
    pub secure_profile: bool,
    pub info_forwarding: InfoForwarding,
    pub floodgate: Option<FloodgateSettings>,
    pub fetch_player_skins: bool,
    pub read_timeout: i64,
    pub debug_level: i32,
    pub log_players_ip: bool,
    pub log_file: Option<PathBuf>,
    pub worker_group_size: i32,
    pub spawn: SpawnSettings,
    pub world: WorldSettings,
    pub player: PlayerSettings,
    pub traffic: TrafficSettings,
    pub presentation: PresentationSettings,
    pub keep_alive_interval: u64,
    pub compression_threshold: i32,
    pub compression_level: u32,
    pub favicon_data_url: Option<String>,
    pub npcs: Vec<Npc>,
    pub holograms: Vec<Hologram>,
    pub menus: HashMap<String, Menu>,
    pub allow_unsupported_versions: bool,
    pub compact_join: bool,
    pub accept_transfers: bool,
    pub messages: KickMessages,
    pub cmd_spawn: String,
    pub cmd_fly: String,
    pub cmd_fly_speed: String,
    pub cmd_transfer: String,
    pub luckperms: LuckPermsSettings,
    pub scoreboard_teams: ScoreboardTeamsSettings,
    pub scoreboard: ScoreboardSettings,
    pub join_items: JoinItems,
}

impl HollowConfig {
    /// Load the configuration from `<root>/config.yml` (creating the default if absent).
    pub fn load(root: &Path) -> Result<HollowConfig, ConfigError> {
        Self::load_from(&root.join("config.yml"), &[])
    }

    /// Load configuration from an explicit settings file, then apply `overlays`.
    ///
    /// The file's parent directory is the root for relative paths and `@file` references. If
    /// the file does not exist, write the embedded default and seed examples if there is
    /// no settings directory. Overlays are applied to the parsed YAML *before* the
    /// typed config is built, so they pass through the same parsing/validation as the
    /// file (components, forwarding secrets, numeric ranges, …).
    pub fn load_from(
        config_path: &Path,
        overlays: &[Overlay],
    ) -> Result<HollowConfig, ConfigError> {
        Self::load_inner(config_path, overlays, true)
    }

    /// Like [`load_from`] but never writes a default file; a missing file falls back to
    /// the embedded defaults. Used by `--healthcheck`, which must not mutate the volume.
    pub fn load_readonly(
        config_path: &Path,
        overlays: &[Overlay],
    ) -> Result<HollowConfig, ConfigError> {
        Self::load_inner(config_path, overlays, false)
    }

    fn load_inner(
        config_path: &Path,
        overlays: &[Overlay],
        create_if_missing: bool,
    ) -> Result<HollowConfig, ConfigError> {
        let root = config_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let text = match fs::read_to_string(config_path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound && create_if_missing => {
                bootstrap::initialize(config_path, root, DEFAULT_SETTINGS)?
            }
            Err(error) if error.kind() == ErrorKind::NotFound => DEFAULT_SETTINGS.to_owned(),
            Err(error) => return Err(error.into()),
        };

        let expanded = validate::expand_env_vars(&text)?;
        let mut conf: serde_norway::Value = serde_norway::from_str(&expanded)?;
        for overlay in overlays {
            overlay.apply(&mut conf);
        }

        let strict = get_bool(&conf, &["strictConfig"], false);
        validate::check_unknown_keys(&conf, strict)?;

        parse_config(&conf, root)
    }
}

// --- SocketAddressSerializer -----------------------------------------------
//
// bind:
//   ip: "localhost"
//   port: 65535
//
// Empty ip -> InetSocketAddress(port)  i.e. wildcard/unspecified address.
fn parse_address(conf: &serde_norway::Value) -> Result<SocketAddr, ConfigError> {
    let ip = get_string(conf, &["bind", "ip"], "");
    let port_raw = get_i64(conf, &["bind", "port"], 0);
    let port = u16::try_from(port_raw).map_err(|_| {
        ConfigError::Semantic(format!(
            "bind.port must be between 0 and 65535, got {port_raw}"
        ))
    })?;

    resolve_addr(&ip, port)
}

/// Resolve an `(ip-or-hostname, port)` pair into a `SocketAddr`.
///
/// Empty ip binds all interfaces (Java's `InetSocketAddress(port)`); a raw IPv4/IPv6
/// literal is used directly; anything else is resolved via DNS, mirroring
/// `InetSocketAddress(host, port)` which resolves at construction time.
fn resolve_addr(ip: &str, port: u16) -> Result<SocketAddr, ConfigError> {
    if ip.is_empty() {
        return Ok(SocketAddr::new(IpAddr::from([0u8, 0, 0, 0]), port));
    }
    if let Ok(parsed) = ip.parse::<IpAddr>() {
        return Ok(SocketAddr::new(parsed, port));
    }
    use std::net::ToSocketAddrs;
    let addr_str = format!("{ip}:{port}");
    addr_str
        .to_socket_addrs()
        .map_err(|e| {
            ConfigError::Semantic(format!("Cannot resolve bind address '{addr_str}': {e}"))
        })?
        .next()
        .ok_or_else(|| ConfigError::Semantic(format!("No addresses resolved for '{addr_str}'")))
}

// --- ComponentSerializer ---------------------------------------------------
//
// node.getString("") passed to ComponentUtils.parse.
fn parse_component(v: &serde_norway::Value, keys: &[&str]) -> Component {
    let s = get_str(v, keys, "");
    hollow_text::parse(s)
}

// --- PingDataSerializer ----------------------------------------------------
fn parse_ping_data(conf: &serde_norway::Value) -> PingData {
    let description = parse_component(conf, &["ping", "description"]);
    let version = parse_component(conf, &["ping", "version"]);
    let protocol = get_i32(conf, &["ping", "protocol"], -1);
    let reply_to_status = get_bool(conf, &["ping", "replyToStatus"], true);
    let show_online_player_count = get_bool(conf, &["ping", "showOnlinePlayerCount"], true);
    PingData {
        description,
        version,
        protocol,
        reply_to_status,
        show_online_player_count,
    }
}

// --- BossBarSerializer -----------------------------------------------------
//
// health must be 0.0..=1.0.
fn parse_boss_bar(conf: &serde_norway::Value) -> Result<BossBar, ConfigError> {
    let node = nav(conf, &["bossBar"])
        .ok_or_else(|| ConfigError::Semantic("Missing 'bossBar' section".into()))?;

    let text = {
        let s = get_str(node, &["text"], "");
        hollow_text::parse(s)
    };

    let health = get_f32(node, &["health"], 0.0);
    if !(0.0..=1.0).contains(&health) {
        return Err(ConfigError::Semantic(
            "BossBar health value must be between 0.0 and 1.0".into(),
        ));
    }

    let color_raw = get_string(node, &["color"], "").to_ascii_uppercase();
    let color = BossBarColor::from_name(&color_raw)
        .ok_or_else(|| ConfigError::Semantic(format!("Invalid bossbar color: '{color_raw}'")))?;

    let div_raw = get_string(node, &["division"], "").to_ascii_uppercase();
    let division = BossBarDivision::from_name(&div_raw)
        .ok_or_else(|| ConfigError::Semantic(format!("Invalid bossbar division: '{div_raw}'")))?;

    Ok(BossBar {
        text,
        health,
        color,
        division,
    })
}

// --- TitleSerializer -------------------------------------------------------
fn parse_title(conf: &serde_norway::Value) -> Title {
    let node_opt = nav(conf, &["title"]);
    let empty_val = serde_norway::Value::Null;
    let node = node_opt.unwrap_or(&empty_val);

    let title_comp = {
        let s = get_str(node, &["title"], "");
        hollow_text::parse(s)
    };
    let subtitle_comp = {
        let s = get_str(node, &["subtitle"], "");
        hollow_text::parse(s)
    };
    let fade_in = get_i32(node, &["fadeIn"], 10);
    let stay = get_i32(node, &["stay"], 100);
    let fade_out = get_i32(node, &["fadeOut"], 10);

    Title {
        title: title_comp,
        subtitle: subtitle_comp,
        fade_in,
        stay,
        fade_out,
    }
}

// --- InfoForwardingSerializer ----------------------------------------------
//
// @-prefix logic for both `secret` and `tokens` entries.
fn parse_info_forwarding(
    conf: &serde_norway::Value,
    root: &Path,
) -> Result<InfoForwarding, ConfigError> {
    let node = nav(conf, &["infoForwarding"])
        .ok_or_else(|| ConfigError::Semantic("Missing 'infoForwarding' section".into()))?;

    // Forwarding type
    let type_raw = get_string(node, &["type"], "").to_ascii_uppercase();
    let forwarding_type = match type_raw.as_str() {
        "NONE" => ForwardingType::None,
        "LEGACY" => ForwardingType::Legacy,
        "MODERN" => ForwardingType::Modern,
        "BUNGEE_GUARD" => ForwardingType::BungeeGuard,
        other => {
            return Err(ConfigError::Semantic(format!(
                "Undefined info forwarding type: '{other}'"
            )));
        }
    };

    // secret — only resolved when type == MODERN
    let secret_key: Vec<u8> = if forwarding_type == ForwardingType::Modern {
        let raw = get_string(node, &["secret"], "");
        let key = resolve_secret(&raw, root)?;
        if key.is_empty() || key == b"<YOUR_SECRET_HERE>" {
            return Err(ConfigError::Semantic(
                "infoForwarding.type=MODERN requires a non-empty, non-placeholder 'infoForwarding.secret'"
                    .into(),
            ));
        }
        key
    } else {
        Vec::new()
    };

    // tokens — only resolved when type == BUNGEE_GUARD
    let tokens: Vec<String> = if forwarding_type == ForwardingType::BungeeGuard {
        let resolved = resolve_tokens(node, root)?;
        if resolved.is_empty() || resolved.iter().any(|t| t == "<BUNGEE_GUARD_TOKEN>") {
            return Err(ConfigError::Semantic(
                "infoForwarding.type=BUNGEE_GUARD requires at least one valid non-placeholder token in 'infoForwarding.tokens'"
                    .into(),
            ));
        }
        resolved
    } else {
        Vec::new()
    };

    Ok(InfoForwarding {
        forwarding_type,
        secret_key,
        tokens,
    })
}

/// Port of `InfoForwardingSerializer.resolveSecret`.
///
/// If the value starts with `@` the file at `root/<rest>` is read and its
/// trimmed UTF-8 content is used as the secret bytes.
fn resolve_secret(raw: &str, root: &Path) -> Result<Vec<u8>, ConfigError> {
    if let Some(rel) = raw.strip_prefix('@') {
        let path = root.join(rel);
        let content = fs::read_to_string(&path).map_err(|e| {
            ConfigError::Semantic(format!(
                "Cannot read external secret file '{}': {e}",
                path.display()
            ))
        })?;
        Ok(content
            .trim_end_matches(&['\r', '\n'][..])
            .as_bytes()
            .to_vec())
    } else {
        Ok(raw.as_bytes().to_vec())
    }
}

/// Port of `InfoForwardingSerializer.resolveTokens`.
///
/// The `tokens` YAML value can be:
///   - a list, where each entry is either an inline token or `@file.txt`
///   - a plain scalar `@file.txt` (whole file, one token per line) or inline token
fn resolve_tokens(node: &serde_norway::Value, root: &Path) -> Result<Vec<String>, ConfigError> {
    let tokens_val = match nav(node, &["tokens"]) {
        Some(v) => v,
        None => return Ok(Vec::new()),
    };

    if let Some(seq) = tokens_val.as_sequence() {
        // List form (may be empty)
        if seq.is_empty() {
            return Ok(Vec::new());
        }
        let mut resolved: Vec<String> = Vec::with_capacity(seq.len());
        for item in seq {
            let entry = item.as_str().unwrap_or("").to_string();
            if entry.starts_with('@') {
                resolved.extend(read_token_file(&entry, root)?);
            } else if !entry.is_empty() {
                resolved.push(entry);
            }
        }
        return Ok(resolved);
    }

    // Scalar form
    if let Some(scalar) = tokens_val.as_str() {
        if scalar.starts_with('@') {
            return read_token_file(scalar, root);
        }
        if !scalar.is_empty() {
            return Ok(vec![scalar.to_string()]);
        }
    }

    Ok(Vec::new())
}

/// Port of `InfoForwardingSerializer.readLines`.
///
/// Read a file referenced by `@<path>`, returning non-blank, non-comment lines.
fn read_token_file(entry: &str, root: &Path) -> Result<Vec<String>, ConfigError> {
    let rel = entry.strip_prefix('@').unwrap_or(entry);
    let path = root.join(rel);
    let content = fs::read_to_string(&path).map_err(|e| {
        ConfigError::Semantic(format!(
            "Cannot read external tokens file '{}': {e}",
            path.display()
        ))
    })?;
    let lines = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    Ok(lines)
}

// ---------------------------------------------------------------------------
// Top-level parse
// ---------------------------------------------------------------------------

fn parse_config(conf: &serde_norway::Value, root: &Path) -> Result<HollowConfig, ConfigError> {
    // bind -> SocketAddr
    let address = parse_address(conf)?;

    // maxPlayers (default 100)
    let max_players = get_i32(conf, &["maxPlayers"], 100);

    // ping
    let ping_data = parse_ping_data(conf);

    // dimension (default THE_END) — tolerate missing/empty by defaulting
    let dimension_type = {
        let raw = get_string(conf, &["dimension"], "").to_ascii_uppercase();
        if raw.is_empty() {
            DimensionType::TheEnd
        } else {
            let canonical = match raw.as_str() {
                "NETHER" => "THE_NETHER",
                "END" => "THE_END",
                other => other,
            };
            DimensionType::from_name(canonical).unwrap_or(DimensionType::TheEnd)
        }
    };

    // gameMode (default 3)
    let game_mode = get_i32(conf, &["gameMode"], 3);

    // secureProfile (default false)
    let secure_profile = get_bool(conf, &["secureProfile"], false);

    // brandName.enable / brandName.content
    let use_brand_name = get_bool(conf, &["brandName", "enable"], false);
    let brand_name = if use_brand_name {
        parse_component(conf, &["brandName", "content"])
    } else {
        Component::empty()
    };

    // joinMessage.enable / joinMessage.text
    let use_join_message = get_bool(conf, &["joinMessage", "enable"], false);
    let join_message = if use_join_message {
        parse_component(conf, &["joinMessage", "text"])
    } else {
        Component::empty()
    };

    // bossBar.enable
    let use_boss_bar = get_bool(conf, &["bossBar", "enable"], false);
    let boss_bar = if use_boss_bar {
        Some(parse_boss_bar(conf)?)
    } else {
        None
    };

    // title.enable
    let use_title = get_bool(conf, &["title", "enable"], false);
    let title = if use_title {
        Some(parse_title(conf))
    } else {
        None
    };

    // playerList.enable / playerList.username
    let use_player_list = get_bool(conf, &["playerList", "enable"], false);
    let player_list_username = get_string(conf, &["playerList", "username"], "");

    // headerAndFooter.enable / header / footer
    let use_header_and_footer = get_bool(conf, &["headerAndFooter", "enable"], false);
    let (player_list_header, player_list_footer) = if use_header_and_footer {
        (
            parse_component(conf, &["headerAndFooter", "header"]),
            parse_component(conf, &["headerAndFooter", "footer"]),
        )
    } else {
        (Component::empty(), Component::empty())
    };

    // infoForwarding
    let info_forwarding = parse_info_forwarding(conf, root)?;
    let floodgate = parse_floodgate(conf, root)?;

    // readTimeout (default 30000)
    let read_timeout = get_i64(conf, &["readTimeout"], 30000);

    // debugLevel (default 2)
    let debug_level = get_i32(conf, &["debugLevel"], 2);

    // logPlayersIp (default true)
    let log_players_ip = get_bool(conf, &["logPlayersIp"], true);
    let log_file = get_string(conf, &["logFile"], "");
    let log_file = {
        let trimmed = log_file.trim();
        (!trimmed.is_empty()).then(|| root.join(trimmed))
    };

    // Tokio workers. `workerThreads` is the live key; the old
    // `netty.threads.workerGroup` is still accepted so existing files keep working.
    let worker_group_size = {
        let n = get_i32(conf, &["workerThreads"], 0);
        if n > 0 {
            n
        } else {
            get_i32(conf, &["netty", "threads", "workerGroup"], 4).max(1)
        }
    };

    // traffic.enable (default false)
    let use_traffic_limits = get_bool(conf, &["traffic", "enable"], false);
    let max_packet_size = get_i32(conf, &["traffic", "maxPacketSize"], -1);
    let interval = get_f64(conf, &["traffic", "interval"], -1.0);
    let max_packet_rate = get_f64(conf, &["traffic", "maxPacketRate"], -1.0);
    let max_packet_bytes_rate = get_f64(conf, &["traffic", "maxPacketBytesRate"], -1.0);

    let spawn_x = get_f64(conf, &["spawn", "x"], 0.5);
    let spawn_y = get_f64(conf, &["spawn", "y"], 400.0);
    let spawn_z = get_f64(conf, &["spawn", "z"], 0.5);
    let spawn_yaw = get_f32(conf, &["spawn", "yaw"], 0.0);
    let spawn_pitch = get_f32(conf, &["spawn", "pitch"], 0.0);
    let view_distance = get_i32(conf, &["world", "viewDistance"], 2).max(2);
    let hardcore = get_bool(conf, &["world", "hardcore"], false);
    let flying = get_bool(conf, &["player", "flying"], true);
    let allow_flight = get_bool(conf, &["player", "allowFlight"], true);
    let flying_speed = get_f32(conf, &["player", "flyingSpeed"], 0.05);
    let keep_alive_interval = get_i64(conf, &["keepAliveInterval"], 15).max(1) as u64;
    let world_time = parse_world_time(conf);
    let lock_time = get_bool(conf, &["world", "lockTime"], false);
    let min_y = get_f64(conf, &["world", "minY"], -64.0);
    let void_teleport = get_bool(conf, &["world", "voidTeleport"], true);
    if void_teleport && spawn_y < min_y {
        return Err(ConfigError::Semantic(format!(
            "spawn.y ({spawn_y}) must be >= world.minY ({min_y}) when world.voidTeleport is enabled"
        )));
    }
    let void_message_template = get_string(conf, &["world", "voidMessage"], "");
    let void_message = hollow_text::parse(&void_message_template);
    let use_action_bar = get_bool(conf, &["actionBar", "enable"], false);
    let action_bar_template = get_string(conf, &["actionBar", "text"], "");
    let action_bar = hollow_text::parse(&action_bar_template);
    let tab_self = get_bool(conf, &["playerList", "self"], true);
    let compression_threshold = get_i32(conf, &["compression", "threshold"], -1);
    let compression_level = get_i32(conf, &["compression", "level"], 6).clamp(0, 9) as u32;
    let favicon_data_url = load_favicon(conf, root);
    let entity_id = get_i32(conf, &["player", "entityId"], 1).max(1);
    // A read-only load may run while another process publishes the defaults.
    let settings_dir = root.join("settings");
    let settings = settings_dir.is_dir().then_some(settings_dir.as_path());
    let npcs = merge_npcs(parse_npcs(conf), settings);
    let holograms = merge_holograms(parse_holograms(conf), settings);
    let menus = merge_menus(parse_menus(conf), settings);
    let allow_unsupported_versions = if nav(conf, &["allowUnsupportedVersions"]).is_some() {
        get_bool(conf, &["allowUnsupportedVersions"], false)
    } else {
        get_bool(conf, &["connection", "allowUnsupportedVersions"], false)
    };
    let compact_join = get_bool(conf, &["connection", "compactJoin"], false);
    let accept_transfers = get_bool(conf, &["acceptTransfers"], false);
    let messages = parse_kick_messages(conf);
    let cmd_spawn = get_string(conf, &["commands", "spawn"], "spawn");
    let cmd_fly = get_string(conf, &["commands", "fly"], "fly");
    let cmd_fly_speed = get_string(conf, &["commands", "flySpeed"], "flyspeed");
    let cmd_transfer = get_string(conf, &["commands", "transfer"], "");
    let schematic_path = {
        let raw = if nav(conf, &["world", "schematic"]).is_some() {
            get_string(conf, &["world", "schematic"], "")
        } else {
            get_string(conf, &["world", "schematicFile"], "")
        };
        if raw.is_empty() {
            None
        } else {
            let p = Path::new(&raw);
            Some(if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            })
        }
    };
    let luckperms = parse_luckperms(conf, root)?;
    let scoreboard_teams = parse_scoreboard_teams(conf);
    let scoreboard = parse_scoreboard_settings(conf, settings);
    let see_others = get_bool(conf, &["player", "seeOthers"], true);
    let reduced_debug_info = get_bool(conf, &["player", "reducedDebugInfo"], false);
    let join_items = parse_join_items(conf);

    Ok(HollowConfig {
        address,
        max_players,
        ping_data,
        dimension_type,
        secure_profile,
        info_forwarding,
        floodgate,
        fetch_player_skins: get_bool(conf, &["fetchPlayerSkins"], false),
        read_timeout,
        debug_level,
        log_players_ip,
        log_file,
        worker_group_size,
        spawn: SpawnSettings {
            x: spawn_x,
            y: spawn_y,
            z: spawn_z,
            yaw: spawn_yaw,
            pitch: spawn_pitch,
        },
        world: WorldSettings {
            view_distance,
            hardcore,
            time: world_time,
            lock_time,
            min_y,
            void_teleport,
            void_message,
            void_message_template,
            schematic_path,
            border: parse_world_border(conf, spawn_x, spawn_z)?,
            pick_items: get_bool(conf, &["world", "pickItems"], false),
        },
        player: PlayerSettings {
            game_mode,
            flying,
            allow_flight,
            flying_speed,
            tab_self,
            entity_id,
            see_others,
            reduced_debug_info,
        },
        traffic: TrafficSettings {
            enable: use_traffic_limits,
            max_packet_size,
            interval,
            max_packet_rate,
            max_packet_bytes_rate,
        },
        presentation: PresentationSettings {
            use_brand_name,
            use_join_message,
            use_boss_bar,
            use_title,
            use_player_list,
            use_header_and_footer,
            use_action_bar,
            brand_name,
            join_message,
            boss_bar,
            title,
            player_list_username,
            player_list_header,
            player_list_footer,
            action_bar,
            action_bar_template,
        },
        keep_alive_interval,
        compression_threshold,
        compression_level,
        favicon_data_url,
        npcs,
        holograms,
        menus,
        allow_unsupported_versions,
        compact_join,
        accept_transfers,
        messages,
        cmd_spawn,
        cmd_fly,
        cmd_fly_speed,
        cmd_transfer,
        luckperms,
        scoreboard_teams,
        scoreboard,
        join_items,
    })
}

fn parse_luckperms(
    conf: &serde_norway::Value,
    root: &Path,
) -> Result<LuckPermsSettings, ConfigError> {
    let enable = get_bool(conf, &["luckperms", "enable"], false);
    let tab_format = get_string(
        conf,
        &["luckperms", "tabFormat"],
        "{prefix}{player}{suffix}",
    );
    let channel = get_string(conf, &["luckperms", "channel"], "hollow:luckperms");
    let placeholders_channel = get_string(
        conf,
        &["luckperms", "placeholdersChannel"],
        "hollow:placeholders",
    );
    let secret_raw = get_string(conf, &["luckperms", "secret"], "");
    let secret = if secret_raw.is_empty() {
        Vec::new()
    } else {
        resolve_secret(&secret_raw, root)?
    };
    if enable && secret.is_empty() {
        return Err(ConfigError::Semantic(
            "luckperms.enable requires luckperms.secret (use '@file' to load from disk)".into(),
        ));
    }
    let max_age_ms = get_i64(conf, &["luckperms", "maxAgeMs"], 15_000).clamp(1_000, 120_000);
    Ok(LuckPermsSettings {
        enable,
        tab_format,
        channel,
        placeholders_channel,
        secret,
        max_age_ms,
    })
}

fn parse_scoreboard_teams(conf: &serde_norway::Value) -> ScoreboardTeamsSettings {
    let enable = if nav(conf, &["scoreboard-teams", "enable"]).is_some() {
        get_bool(conf, &["scoreboard-teams", "enable"], true)
    } else if nav(conf, &["scoreboard-teams", "enabled"]).is_some() {
        get_bool(conf, &["scoreboard-teams", "enabled"], true)
    } else if nav(conf, &["scoreboardTeams", "enable"]).is_some() {
        get_bool(conf, &["scoreboardTeams", "enable"], true)
    } else {
        get_bool(conf, &["scoreboardTeams", "enabled"], true)
    };
    let case_sensitive = get_bool(
        conf,
        &["scoreboard-teams", "case-sensitive-sorting"],
        get_bool(
            conf,
            &["scoreboardTeams", "caseSensitiveSorting"],
            get_bool(conf, &["scoreboard-teams", "caseSensitiveSorting"], true),
        ),
    );
    let defaults = ["LUCKPERMS_WEIGHT", "PLACEHOLDER_A_TO_Z:%player%"];
    let lines = get_string_list(conf, &["scoreboard-teams", "sorting-types"], &defaults);
    let lines = if nav(conf, &["scoreboard-teams", "sorting-types"]).is_some()
        || nav(conf, &["scoreboardTeams", "sortingTypes"]).is_none()
    {
        lines
    } else {
        get_string_list(conf, &["scoreboardTeams", "sortingTypes"], &defaults)
    };
    ScoreboardTeamsSettings {
        enable,
        case_sensitive,
        sorting_types: lines,
    }
}

fn parse_world_border(
    conf: &serde_norway::Value,
    spawn_x: f64,
    spawn_z: f64,
) -> Result<Option<WorldBorderSettings>, ConfigError> {
    if !get_bool(conf, &["world", "border", "enable"], false) {
        return Ok(None);
    }
    let border = WorldBorderSettings {
        center_x: get_f64(conf, &["world", "border", "centerX"], spawn_x),
        center_z: get_f64(conf, &["world", "border", "centerZ"], spawn_z),
        diameter: get_f64(conf, &["world", "border", "diameter"], 128.0),
        warning_distance: get_i32(conf, &["world", "border", "warningDistance"], 5).max(0),
        warning_time: get_i32(conf, &["world", "border", "warningTime"], 15).max(0),
    };
    let max = f64::from(WorldBorderSettings::ABSOLUTE_MAX_SIZE);
    if !(1.0..=2.0 * max).contains(&border.diameter)
        || !(-max..=max).contains(&border.center_x)
        || !(-max..=max).contains(&border.center_z)
    {
        return Err(ConfigError::Semantic(
            "world.border requires a valid finite diameter and center".into(),
        ));
    }
    if !border.contains(spawn_x, spawn_z) {
        return Err(ConfigError::Semantic(
            "spawn must be inside the enabled world border".into(),
        ));
    }
    Ok(Some(border))
}

fn parse_kick_messages(conf: &serde_norway::Value) -> KickMessages {
    let mut out = KickMessages::default();
    let Some(node) = nav(conf, &["messages"]) else {
        return out;
    };
    let apply = |key: &str, target: &mut Component| {
        if nav(node, &[key]).is_some() {
            *target = hollow_text::parse(&get_string(node, &[key], ""));
        }
    };
    apply("serverFull", &mut out.server_full);
    apply("alreadyConnected", &mut out.already_connected);
    apply("missingProfile", &mut out.missing_profile);
    apply("timedOut", &mut out.timed_out);
    apply("unsupportedVersion", &mut out.unsupported_version);
    apply("transfersDisabled", &mut out.transfers_disabled);
    apply("invalidHandshake", &mut out.invalid_handshake);
    apply("invalidUsername", &mut out.invalid_username);
    apply("proxyRequired", &mut out.proxy_required);
    apply("velocityRequired", &mut out.velocity_required);
    apply("velocityVerifyFailed", &mut out.velocity_verify_failed);
    apply(
        "modernForwardingVersion",
        &mut out.modern_forwarding_version,
    );
    apply("bungeeGuardInvalid", &mut out.bungee_guard_invalid);
    apply("floodgateVerifyFailed", &mut out.floodgate_verify_failed);
    apply(
        "floodgateTransportMismatch",
        &mut out.floodgate_transport_mismatch,
    );
    apply(
        "floodgateIdentityMismatch",
        &mut out.floodgate_identity_mismatch,
    );
    out
}

fn parse_world_time(conf: &serde_norway::Value) -> i64 {
    if let Some(n) = nav(conf, &["world", "time"]).and_then(|v| v.as_i64()) {
        return n.clamp(0, 24000);
    }
    match get_str(conf, &["world", "time"], "day")
        .to_ascii_lowercase()
        .as_str()
    {
        "noon" => 6000,
        "night" => 13000,
        "midnight" => 18000,
        _ => 1000,
    }
}

fn load_favicon(conf: &serde_norway::Value, root: &Path) -> Option<String> {
    use base64::Engine as _;
    const MAX_FAVICON_BYTES: u64 = 256 * 1024;
    let rel = get_str(conf, &["ping", "favicon"], "server-icon.png");
    if rel.is_empty() {
        return None;
    }
    let path = root.join(rel);
    let meta = fs::metadata(&path).ok()?;
    if meta.len() > MAX_FAVICON_BYTES {
        return None;
    }
    let png = fs::read(&path)
        .ok()
        .filter(|b| b.starts_with(&[0x89, b'P', b'N', b'G']))?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::prelude::BASE64_STANDARD.encode(&png)
    ))
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_norway;

    struct TestConfigDir(PathBuf);

    impl TestConfigDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("hollow-config-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestConfigDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn default_conf() -> serde_norway::Value {
        serde_norway::from_str(DEFAULT_SETTINGS).expect("default settings must parse")
    }

    #[test]
    fn existing_config_keeps_inline_features_without_seeding_examples() {
        for filename in ["settings.yml", "custom.yml"] {
            let root = TestConfigDir::new();
            let config_path = root.0.join(filename);
            fs::write(
                &config_path,
                "infoForwarding: { type: NONE }\nbossBar: { enable: false }\nmenus:\n  servers:\n    title: My servers\n",
            )
            .unwrap();

            let config = HollowConfig::load_from(&config_path, &[]).unwrap();

            assert_eq!(config.menus["servers"].title, "My servers");
            assert!(!root.0.join("settings").exists());
        }
    }

    #[test]
    fn first_start_preserves_an_operator_owned_settings_directory() {
        let root = TestConfigDir::new();
        let settings = root.0.join("settings");
        fs::create_dir(&settings).unwrap();

        let config = HollowConfig::load(&root.0).unwrap();

        assert!(root.0.join("config.yml").is_file());
        assert!(config.menus.is_empty());
        assert!(fs::read_dir(&settings).unwrap().next().is_none());
    }

    #[test]
    fn explicit_config_named_settings_takes_precedence_over_examples() {
        let root = TestConfigDir::new();
        let path = root.0.join("settings");

        let config = HollowConfig::load_from(&path, &[]).unwrap();

        assert!(path.is_file());
        assert_eq!(config.address.port(), 25567);
        assert!(config.menus.is_empty());
    }

    #[test]
    fn concurrent_first_loads_see_only_complete_default_settings() {
        let root = TestConfigDir::new();
        let config_path = root.0.join("config.yml");
        let ready = std::sync::Barrier::new(16);
        std::thread::scope(|scope| {
            let loads: Vec<_> = (0..16)
                .map(|index| {
                    let (ready, config_path) = (&ready, &config_path);
                    scope.spawn(move || {
                        let readonly = index % 2 == 0;
                        ready.wait();
                        let config = if readonly {
                            HollowConfig::load_readonly(config_path, &[])
                        } else {
                            HollowConfig::load_from(config_path, &[])
                        }
                        .unwrap();
                        (readonly, config)
                    })
                })
                .collect();

            for load in loads {
                let (readonly, config) = load.join().unwrap();
                if readonly && config.menus.is_empty() {
                    assert!(config.npcs.is_empty());
                    assert!(config.holograms.is_empty());
                    assert!(config.scoreboard.boards.is_empty());
                    continue;
                }
                assert!(config.menus.contains_key("servers"));
                assert_eq!(config.npcs[0].id, "play");
                assert_eq!(config.holograms[0].id, "welcome");
                assert_eq!(config.scoreboard.boards.len(), 2);
            }
        });
    }

    #[test]
    fn first_load_recovers_from_interrupted_staging() {
        let root = TestConfigDir::new();
        let staging = root.0.join(".hollow-init");
        fs::create_dir_all(staging.join("settings/menus")).unwrap();
        fs::write(staging.join("config.yml"), "bind: [").unwrap();
        fs::write(
            staging.join("settings/menus/servers.yml"),
            "title: Interrupted example",
        )
        .unwrap();

        let config = HollowConfig::load(&root.0).unwrap();

        assert_eq!(config.menus["servers"].title, "<blue>Servers");
        assert_eq!(config.scoreboard.boards.len(), 2);
        assert_eq!(config.address.port(), 25567);
    }

    #[test]
    fn readonly_load_leaves_a_missing_config_and_settings_untouched() {
        let root = TestConfigDir::new();
        let config_path = root.0.join("config.yml");

        let config = HollowConfig::load_readonly(&config_path, &[]).unwrap();

        assert_eq!(config.address.port(), 25567);
        assert!(fs::read_dir(&root.0).unwrap().next().is_none());
    }

    #[test]
    fn default_max_players() {
        let c = default_conf();
        assert_eq!(get_i32(&c, &["maxPlayers"], 100), 100);
    }

    #[test]
    fn default_game_mode() {
        let c = default_conf();
        assert_eq!(get_i32(&c, &["gameMode"], 3), 3);
    }

    #[test]
    fn transfers_and_reduced_debug_are_disabled_by_default() {
        let config = parse_config(&default_conf(), Path::new(".")).unwrap();
        assert!(!config.accept_transfers);
        assert!(!config.player.reduced_debug_info);
    }

    #[test]
    fn cli_overrides_can_enable_transfers_and_reduced_debug() {
        let mut config = default_conf();
        Overlay::set("acceptTransfers", "true").apply(&mut config);
        Overlay::set("player.reducedDebugInfo", "true").apply(&mut config);
        let config = parse_config(&config, Path::new(".")).unwrap();
        assert!(config.accept_transfers);
        assert!(config.player.reduced_debug_info);
    }

    #[test]
    fn outgoing_transfer_command_is_opt_in_independently_of_inbound_transfers() {
        let mut yaml = default_conf();
        Overlay::set("acceptTransfers", "true").apply(&mut yaml);
        let config = parse_config(&yaml, Path::new(".")).unwrap();
        assert!(config.accept_transfers);
        assert!(config.cmd_transfer.is_empty());

        Overlay::set("commands.transfer", "go").apply(&mut yaml);
        Overlay::set("acceptTransfers", "false").apply(&mut yaml);
        let config = parse_config(&yaml, Path::new(".")).unwrap();
        assert!(!config.accept_transfers);
        assert_eq!(config.cmd_transfer, "go");
    }

    #[test]
    fn enabled_world_border_defaults_to_spawn_and_requires_spawn_inside() {
        let mut yaml = default_conf();
        assert!(parse_world_border(&yaml, 10.0, 40.0).unwrap().is_none());
        Overlay::set("world.border.enable", "true").apply(&mut yaml);
        let border = parse_world_border(&yaml, 10.0, 40.0).unwrap().unwrap();
        assert_eq!((border.center_x, border.center_z), (10.0, 40.0));
        assert!(border.contains(74.0, 40.0));
        assert!(!border.contains(74.5, 40.0));

        Overlay::set("world.border.centerX", "1000").apply(&mut yaml);
        assert!(parse_world_border(&yaml, 10.0, 40.0).is_err());
    }

    #[test]
    fn default_dimension() {
        let c = default_conf();
        let raw = get_string(&c, &["dimension"], "").to_ascii_uppercase();
        let canonical = match raw.as_str() {
            "NETHER" => "THE_NETHER",
            "END" => "THE_END",
            other => other,
        };
        assert_eq!(
            DimensionType::from_name(canonical),
            Some(DimensionType::TheEnd)
        );
    }

    #[test]
    fn default_read_timeout() {
        let c = default_conf();
        assert_eq!(get_i64(&c, &["readTimeout"], 30000), 30000);
    }

    #[test]
    fn default_debug_level() {
        let c = default_conf();
        assert_eq!(get_i32(&c, &["debugLevel"], 2), 2);
    }

    #[test]
    fn default_log_players_ip() {
        let c = default_conf();
        assert!(get_bool(&c, &["logPlayersIp"], true));
    }

    #[test]
    fn optional_log_file_resolves_against_config_directory() {
        let root = Path::new("config-root");
        let mut yaml = default_conf();
        assert!(parse_config(&yaml, root).unwrap().log_file.is_none());

        Overlay::str(&["logFile"], "hollow.log").apply(&mut yaml);
        assert_eq!(
            parse_config(&yaml, root).unwrap().log_file,
            Some(root.join("hollow.log")),
        );

        Overlay::str(&["logFile"], "").apply(&mut yaml);
        assert!(parse_config(&yaml, root).unwrap().log_file.is_none());
    }

    #[test]
    fn default_worker_threads() {
        let c = default_conf();
        assert_eq!(get_i32(&c, &["workerThreads"], 4), 4);
        assert!(nav(&c, &["netty"]).is_none());
    }

    #[test]
    fn default_protocol() {
        let c = default_conf();
        assert_eq!(get_i32(&c, &["ping", "protocol"], -1), -1);
    }

    #[test]
    fn default_boss_bar() {
        let c = default_conf();
        assert!(get_bool(&c, &["bossBar", "enable"], false));
        let bb = parse_boss_bar(&c).expect("bossBar must parse");
        assert!((bb.health - 1.0f32).abs() < 1e-6);
        assert_eq!(bb.color, BossBarColor::Blue);
        assert_eq!(bb.division, BossBarDivision::Solid);
    }

    #[test]
    fn default_title() {
        let c = default_conf();
        assert!(get_bool(&c, &["title", "enable"], false));
        let t = parse_title(&c);
        assert_eq!(t.fade_in, 10);
        assert_eq!(t.stay, 100);
        assert_eq!(t.fade_out, 10);
    }

    #[test]
    fn default_scoreboard() {
        let c = default_conf();
        assert!(get_bool(&c, &["scoreboard", "enable"], false));
        assert_eq!(get_string(&c, &["scoreboard", "toggleCommand"], ""), "sb");
    }

    #[test]
    fn default_scoreboard_teams() {
        let c = default_conf();
        let settings = parse_scoreboard_teams(&c);
        assert!(settings.enable);
        assert!(settings.case_sensitive);
        let teams = crate::play::tab_sort::ScoreboardTeams::from_settings(&settings);
        let used = std::collections::HashSet::new();
        let high = teams.team_name(
            &crate::play::tab_sort::SortCtx {
                player: "Steve",
                weight: 80,
                ..crate::play::tab_sort::SortCtx::default()
            },
            &used,
        );
        let low = teams.team_name(
            &crate::play::tab_sort::SortCtx {
                player: "Steve",
                weight: 1,
                ..crate::play::tab_sort::SortCtx::default()
            },
            &used,
        );
        assert!(high < low);
        assert!(high.contains('S') || high.contains('s'));
    }

    #[test]
    fn default_traffic() {
        let c = default_conf();
        // The default config.yml has traffic.enable: true
        assert!(get_bool(&c, &["traffic", "enable"], false));
        assert_eq!(get_i32(&c, &["traffic", "maxPacketSize"], -1), 8192);
        assert!((get_f64(&c, &["traffic", "interval"], -1.0) - 7.0).abs() < 1e-9);
        assert!((get_f64(&c, &["traffic", "maxPacketRate"], -1.0) - 500.0).abs() < 1e-9);
        assert!((get_f64(&c, &["traffic", "maxPacketBytesRate"], -1.0) - 2048.0).abs() < 1e-9);
    }

    #[test]
    fn address_empty_ip_is_wildcard() {
        let yaml = "bind:\n  ip: \"\"\n  port: 25567\n";
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let addr = parse_address(&c).unwrap();
        assert_eq!(addr.port(), 25567);
        assert!(addr.ip().is_unspecified());
    }

    #[test]
    fn address_localhost() {
        let yaml = "bind:\n  ip: \"127.0.0.1\"\n  port: 25567\n";
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let addr = parse_address(&c).unwrap();
        assert_eq!(addr.port(), 25567);
        assert_eq!(addr.ip().to_string(), "127.0.0.1");
    }

    #[test]
    fn forwarding_none() {
        let yaml = "infoForwarding:\n  type: NONE\n  secret: \"\"\n  tokens:\n";
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let fwd = parse_info_forwarding(&c, Path::new(".")).unwrap();
        assert_eq!(fwd.forwarding_type, ForwardingType::None);
        assert!(fwd.secret_key.is_empty());
        assert!(fwd.tokens.is_empty());
    }

    #[test]
    fn forwarding_modern_inline_secret() {
        let yaml = "infoForwarding:\n  type: MODERN\n  secret: \"mysecret\"\n  tokens:\n";
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let fwd = parse_info_forwarding(&c, Path::new(".")).unwrap();
        assert_eq!(fwd.forwarding_type, ForwardingType::Modern);
        assert_eq!(fwd.secret_key, b"mysecret");
    }

    #[test]
    fn forwarding_bungee_guard_inline_tokens() {
        let yaml = "infoForwarding:\n  type: BUNGEE_GUARD\n  secret: \"\"\n  tokens:\n    - tok1\n    - tok2\n";
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let fwd = parse_info_forwarding(&c, Path::new(".")).unwrap();
        assert_eq!(fwd.forwarding_type, ForwardingType::BungeeGuard);
        assert_eq!(fwd.tokens, vec!["tok1".to_string(), "tok2".to_string()]);
    }

    #[test]
    fn dimension_alias_nether() {
        let yaml = "dimension: NETHER\n";
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let raw = get_string(&c, &["dimension"], "").to_ascii_uppercase();
        let canonical = match raw.as_str() {
            "NETHER" => "THE_NETHER",
            "END" => "THE_END",
            other => other,
        };
        assert_eq!(
            DimensionType::from_name(canonical),
            Some(DimensionType::TheNether)
        );
    }
}
