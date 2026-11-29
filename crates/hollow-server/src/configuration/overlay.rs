// SPDX-License-Identifier: GPL-3.0-only

//! CLI / environment overlays applied to the YAML tree before typed parse.

use std::net::SocketAddr;

/// A single configuration override: a `config.yml` key path and the value to set
/// there. Built from CLI flags and `HOLLOW_*` environment variables and applied to the
/// parsed YAML before the typed config is built — so overrides reuse all of the file's
/// parsing and validation.
#[derive(Debug, Clone)]
pub struct Overlay {
    path: Vec<String>,
    value: serde_norway::Value,
}

impl Overlay {
    fn raw(path: &[&str], value: serde_norway::Value) -> Overlay {
        Overlay {
            path: path.iter().map(|s| s.to_string()).collect(),
            value,
        }
    }

    /// String-valued override at `path`.
    pub fn str(path: &[&str], value: impl Into<String>) -> Overlay {
        Overlay::raw(path, serde_norway::Value::String(value.into()))
    }
    /// Integer-valued override.
    pub fn int(path: &[&str], value: i64) -> Overlay {
        Overlay::raw(path, serde_norway::Value::Number(value.into()))
    }
    /// Float-valued override.
    pub fn float(path: &[&str], value: f64) -> Overlay {
        Overlay::raw(path, serde_norway::Value::Number(value.into()))
    }
    /// Boolean-valued override.
    pub fn bool(path: &[&str], value: bool) -> Overlay {
        Overlay::raw(path, serde_norway::Value::Bool(value))
    }

    /// Override from a dotted `key.path=value` string (the `--set` escape hatch). The
    /// value is parsed as a YAML scalar, so `true`/`123`/`1.5` get their natural types
    /// and anything else stays a string. An empty value stays `""` (not `null`).
    pub fn set(dotted_key: &str, raw_value: &str) -> Overlay {
        let path: Vec<String> = dotted_key
            .split('.')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        let value = if raw_value.is_empty() {
            serde_norway::Value::String(String::new())
        } else {
            serde_norway::from_str::<serde_norway::Value>(raw_value)
                .unwrap_or_else(|_| serde_norway::Value::String(raw_value.to_string()))
        };
        Overlay { path, value }
    }

    pub(crate) fn apply(&self, conf: &mut serde_norway::Value) {
        if !self.path.is_empty() {
            set_yaml_path(conf, &self.path, self.value.clone());
        }
    }
}

/// Set a (possibly nested) key path in a YAML mapping, creating intermediate maps.
fn set_yaml_path(node: &mut serde_norway::Value, path: &[String], value: serde_norway::Value) {
    use serde_norway::{Mapping, Value};
    if !node.is_mapping() {
        *node = Value::Mapping(Mapping::new());
    }
    let map = node.as_mapping_mut().expect("ensured mapping above");
    let key = Value::String(path[0].clone());
    if path.len() == 1 {
        map.insert(key, value);
        return;
    }
    let child = map
        .entry(key)
        .or_insert_with(|| Value::Mapping(Mapping::new()));
    set_yaml_path(child, &path[1..], value);
}

/// Split `host:port` (also `[::1]:port` and raw `ip:port`) into parts; `None` if no
/// parseable port is present.
fn split_host_port(s: &str) -> Option<(String, u16)> {
    if let Ok(sa) = s.parse::<SocketAddr>() {
        return Some((sa.ip().to_string(), sa.port()));
    }
    let (host, port) = s.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    Some((host.to_string(), port))
}

/// `*` is a friendly spelling of "bind all interfaces"; `config.yml` uses an empty ip.
fn normalize_host(host: &str) -> String {
    if host == "*" {
        String::new()
    } else {
        host.to_string()
    }
}

/// Lenient boolean parse (`true/false/1/0/yes/no/on/off`), à la itzg/minecraft-server.
fn parse_bool(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" | "y" => Some(true),
        "false" | "0" | "no" | "off" | "n" => Some(false),
        _ => None,
    }
}

fn env_str(v: &mut Vec<Overlay>, key: &str, path: &[&str]) {
    if let Ok(val) = std::env::var(key) {
        v.push(Overlay::str(path, val));
    }
}
fn env_int(v: &mut Vec<Overlay>, key: &str, path: &[&str]) {
    if let Ok(val) = std::env::var(key)
        && let Ok(n) = val.trim().parse::<i64>()
    {
        v.push(Overlay::int(path, n));
    }
}
fn env_float(v: &mut Vec<Overlay>, key: &str, path: &[&str]) {
    if let Ok(val) = std::env::var(key)
        && let Ok(f) = val.trim().parse::<f64>()
    {
        v.push(Overlay::float(path, f));
    }
}
fn env_bool(v: &mut Vec<Overlay>, key: &str, path: &[&str]) {
    if let Ok(val) = std::env::var(key)
        && let Some(b) = parse_bool(&val)
    {
        v.push(Overlay::bool(path, b));
    }
}
/// A content var that also enables its section (e.g. `HOLLOW_BRAND` sets the brand text
/// and flips `brandName.enable` on).
fn env_section(v: &mut Vec<Overlay>, key: &str, content: &[&str], enable: &[&str]) {
    if let Ok(val) = std::env::var(key) {
        v.push(Overlay::str(content, val));
        v.push(Overlay::bool(enable, true));
    }
}

/// Collect supported `HOLLOW_*` environment overrides. Apply content variables before
/// enable toggles so content variables can auto-enable their section and the
/// explicit `*_ENABLE` toggles (pushed last) win.
pub fn env_overlays() -> Vec<Overlay> {
    let mut v: Vec<Overlay> = Vec::new();

    // bind / capacity
    if let Ok(bind) = std::env::var("HOLLOW_BIND")
        && let Some((h, p)) = split_host_port(&bind)
    {
        v.push(Overlay::str(&["bind", "ip"], normalize_host(&h)));
        v.push(Overlay::int(&["bind", "port"], p as i64));
    }
    if let Ok(h) = std::env::var("HOLLOW_HOST") {
        v.push(Overlay::str(&["bind", "ip"], normalize_host(&h)));
    }
    env_int(&mut v, "HOLLOW_PORT", &["bind", "port"]);
    env_int(&mut v, "HOLLOW_MAX_PLAYERS", &["maxPlayers"]);

    // ping / appearance
    if let Ok(m) =
        std::env::var("HOLLOW_MOTD").or_else(|_| std::env::var("HOLLOW_PING_DESCRIPTION"))
    {
        v.push(Overlay::str(&["ping", "description"], m));
    }
    env_str(&mut v, "HOLLOW_VERSION_NAME", &["ping", "version"]);
    env_int(&mut v, "HOLLOW_PROTOCOL", &["ping", "protocol"]);
    env_bool(
        &mut v,
        "HOLLOW_PING_REPLY_TO_STATUS",
        &["ping", "replyToStatus"],
    );
    env_bool(
        &mut v,
        "HOLLOW_PING_SHOW_ONLINE_PLAYER_COUNT",
        &["ping", "showOnlinePlayerCount"],
    );
    env_str(&mut v, "HOLLOW_DIMENSION", &["dimension"]);
    env_int(&mut v, "HOLLOW_GAMEMODE", &["gameMode"]);
    env_bool(&mut v, "HOLLOW_SECURE_PROFILE", &["secureProfile"]);

    // sections (content auto-enables)
    env_section(
        &mut v,
        "HOLLOW_BRAND",
        &["brandName", "content"],
        &["brandName", "enable"],
    );
    env_section(
        &mut v,
        "HOLLOW_JOIN_MESSAGE",
        &["joinMessage", "text"],
        &["joinMessage", "enable"],
    );
    env_section(
        &mut v,
        "HOLLOW_PLAYER_LIST_USERNAME",
        &["playerList", "username"],
        &["playerList", "enable"],
    );
    env_section(
        &mut v,
        "HOLLOW_HEADER",
        &["headerAndFooter", "header"],
        &["headerAndFooter", "enable"],
    );
    env_section(
        &mut v,
        "HOLLOW_FOOTER",
        &["headerAndFooter", "footer"],
        &["headerAndFooter", "enable"],
    );
    env_section(
        &mut v,
        "HOLLOW_BOSSBAR_TEXT",
        &["bossBar", "text"],
        &["bossBar", "enable"],
    );
    env_str(&mut v, "HOLLOW_BOSSBAR_COLOR", &["bossBar", "color"]);
    env_str(&mut v, "HOLLOW_BOSSBAR_DIVISION", &["bossBar", "division"]);
    env_float(&mut v, "HOLLOW_BOSSBAR_HEALTH", &["bossBar", "health"]);
    env_section(
        &mut v,
        "HOLLOW_TITLE",
        &["title", "title"],
        &["title", "enable"],
    );
    env_section(
        &mut v,
        "HOLLOW_SUBTITLE",
        &["title", "subtitle"],
        &["title", "enable"],
    );
    env_int(&mut v, "HOLLOW_TITLE_FADE_IN", &["title", "fadeIn"]);
    env_int(&mut v, "HOLLOW_TITLE_STAY", &["title", "stay"]);
    env_int(&mut v, "HOLLOW_TITLE_FADE_OUT", &["title", "fadeOut"]);

    // info forwarding
    if let Ok(t) =
        std::env::var("HOLLOW_FORWARDING").or_else(|_| std::env::var("HOLLOW_FORWARDING_TYPE"))
    {
        v.push(Overlay::str(&["infoForwarding", "type"], t));
    }
    if let Ok(secret) = std::env::var("HOLLOW_FORWARDING_SECRET")
        && !secret.is_empty()
    {
        v.push(Overlay::str(&["infoForwarding", "secret"], secret));
    }
    if let Ok(t) = std::env::var("HOLLOW_FORWARDING_TOKENS")
        && !t.trim().is_empty()
    {
        let seq = t
            .split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| serde_norway::Value::String(s.to_string()))
            .collect();
        v.push(Overlay::raw(
            &["infoForwarding", "tokens"],
            serde_norway::Value::Sequence(seq),
        ));
    }

    // Floodgate and EduFloodgate authentication
    for (key, field) in [
        ("HOLLOW_FLOODGATE_ENABLE", "enable"),
        ("HOLLOW_FLOODGATE_EDUCATION", "education"),
        ("HOLLOW_FLOODGATE_REPLACE_SPACES", "replaceSpaces"),
        (
            "HOLLOW_FLOODGATE_EDUCATION_UUID_LEGACY",
            "educationUuidLegacy",
        ),
    ] {
        env_bool(&mut v, key, &["floodgate", field]);
    }
    for (key, field) in [
        ("HOLLOW_FLOODGATE_KEY_FILE", "keyFile"),
        ("HOLLOW_FLOODGATE_USERNAME_PREFIX", "usernamePrefix"),
        (
            "HOLLOW_FLOODGATE_EDUCATION_USERNAME_PREFIX",
            "educationUsernamePrefix",
        ),
    ] {
        env_str(&mut v, key, &["floodgate", field]);
    }
    if let Ok(peers) = std::env::var("HOLLOW_FLOODGATE_TRUSTED_PEERS") {
        let values = peers
            .split([',', '\n'])
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| serde_norway::Value::String(value.to_owned()))
            .collect();
        v.push(Overlay::raw(
            &["floodgate", "trustedPeers"],
            serde_norway::Value::Sequence(values),
        ));
    }

    // networking / logging
    env_bool(&mut v, "HOLLOW_FETCH_PLAYER_SKINS", &["fetchPlayerSkins"]);
    env_int(&mut v, "HOLLOW_READ_TIMEOUT", &["readTimeout"]);
    env_bool(&mut v, "HOLLOW_ACCEPT_TRANSFERS", &["acceptTransfers"]);
    env_int(&mut v, "HOLLOW_DEBUG_LEVEL", &["debugLevel"]);
    env_bool(&mut v, "HOLLOW_LOG_PLAYERS_IP", &["logPlayersIp"]);
    env_str(&mut v, "HOLLOW_LOG_FILE", &["logFile"]);
    env_int(&mut v, "HOLLOW_WORKER_THREADS", &["workerThreads"]);

    // traffic limits
    env_bool(&mut v, "HOLLOW_TRAFFIC_ENABLE", &["traffic", "enable"]);
    env_int(
        &mut v,
        "HOLLOW_MAX_PACKET_SIZE",
        &["traffic", "maxPacketSize"],
    );
    env_float(&mut v, "HOLLOW_TRAFFIC_INTERVAL", &["traffic", "interval"]);
    env_float(
        &mut v,
        "HOLLOW_MAX_PACKET_RATE",
        &["traffic", "maxPacketRate"],
    );
    env_float(
        &mut v,
        "HOLLOW_MAX_PACKET_BYTES_RATE",
        &["traffic", "maxPacketBytesRate"],
    );

    // explicit enable toggles last, so they override the section-content auto-enable
    env_bool(&mut v, "HOLLOW_PLAYER_LIST", &["playerList", "enable"]);
    env_bool(&mut v, "HOLLOW_BRAND_ENABLE", &["brandName", "enable"]);
    env_bool(
        &mut v,
        "HOLLOW_JOIN_MESSAGE_ENABLE",
        &["joinMessage", "enable"],
    );
    env_bool(
        &mut v,
        "HOLLOW_HEADER_FOOTER_ENABLE",
        &["headerAndFooter", "enable"],
    );
    env_bool(&mut v, "HOLLOW_BOSSBAR_ENABLE", &["bossBar", "enable"]);
    env_bool(&mut v, "HOLLOW_TITLE_ENABLE", &["title", "enable"]);
    env_bool(&mut v, "HOLLOW_SEE_OTHERS", &["player", "seeOthers"]);
    env_bool(
        &mut v,
        "HOLLOW_PLAYER_REDUCED_DEBUG_INFO",
        &["player", "reducedDebugInfo"],
    );
    env_str(
        &mut v,
        "HOLLOW_COMMANDS_FLY_SPEED",
        &["commands", "flySpeed"],
    );
    env_str(
        &mut v,
        "HOLLOW_COMMANDS_TRANSFER",
        &["commands", "transfer"],
    );
    env_bool(&mut v, "HOLLOW_JOIN_ITEMS_ENABLE", &["joinItems", "enable"]);
    env_bool(
        &mut v,
        "HOLLOW_SCOREBOARD_TEAMS_ENABLE",
        &["scoreboard-teams", "enable"],
    );
    env_bool(
        &mut v,
        "HOLLOW_SCOREBOARD_ENABLE",
        &["scoreboard", "enable"],
    );
    env_int(
        &mut v,
        "HOLLOW_SCOREBOARD_REFRESH",
        &["scoreboard", "refreshSeconds"],
    );
    env_bool(
        &mut v,
        "HOLLOW_CASE_SENSITIVE_SORTING",
        &["scoreboard-teams", "case-sensitive-sorting"],
    );

    env_float(&mut v, "HOLLOW_SPAWN_X", &["spawn", "x"]);
    env_float(&mut v, "HOLLOW_SPAWN_Y", &["spawn", "y"]);
    env_float(&mut v, "HOLLOW_SPAWN_Z", &["spawn", "z"]);
    env_int(&mut v, "HOLLOW_VIEW_DISTANCE", &["world", "viewDistance"]);
    env_bool(&mut v, "HOLLOW_WORLD_PICK_ITEMS", &["world", "pickItems"]);
    env_bool(
        &mut v,
        "HOLLOW_WORLD_BORDER_ENABLE",
        &["world", "border", "enable"],
    );
    env_float(
        &mut v,
        "HOLLOW_WORLD_BORDER_DIAMETER",
        &["world", "border", "diameter"],
    );
    env_float(
        &mut v,
        "HOLLOW_WORLD_BORDER_CENTER_X",
        &["world", "border", "centerX"],
    );
    env_float(
        &mut v,
        "HOLLOW_WORLD_BORDER_CENTER_Z",
        &["world", "border", "centerZ"],
    );
    env_int(
        &mut v,
        "HOLLOW_WORLD_BORDER_WARNING_DISTANCE",
        &["world", "border", "warningDistance"],
    );
    env_int(
        &mut v,
        "HOLLOW_WORLD_BORDER_WARNING_TIME",
        &["world", "border", "warningTime"],
    );
    env_int(&mut v, "HOLLOW_KEEP_ALIVE_INTERVAL", &["keepAliveInterval"]);
    env_int(
        &mut v,
        "HOLLOW_COMPRESSION_THRESHOLD",
        &["compression", "threshold"],
    );
    env_section(
        &mut v,
        "HOLLOW_ACTION_BAR",
        &["actionBar", "text"],
        &["actionBar", "enable"],
    );
    env_bool(&mut v, "HOLLOW_ACTION_BAR_ENABLE", &["actionBar", "enable"]);
    env_bool(
        &mut v,
        "HOLLOW_COMPACT_JOIN",
        &["connection", "compactJoin"],
    );
    env_bool(&mut v, "HOLLOW_STRICT_CONFIG", &["strictConfig"]);

    v
}
