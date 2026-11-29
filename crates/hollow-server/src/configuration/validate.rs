// SPDX-License-Identifier: GPL-3.0-only

//! `${ENV_VAR}` expansion inside YAML files and unknown-key typo checks.

use std::env;

use super::error::ConfigError;
use crate::server::log;

/// Expand `${VAR}` and `${VAR:-default}` references in a YAML document.
///
/// Escaped `\${VAR}` produces literal `${VAR}`. Comment lines starting with `#`
/// are left untouched so examples inside comments never fail startup.
pub(super) fn expand_env_vars(input: &str) -> Result<String, ConfigError> {
    expand_env_vars_with(input, |name| env::var(name).ok())
}

fn expand_env_vars_with(
    input: &str,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<String, ConfigError> {
    if !input.contains("${") {
        return Ok(input.to_owned());
    }
    let mut out = String::with_capacity(input.len());
    for chunk in input.split_inclusive('\n') {
        if chunk.trim_start().starts_with('#') {
            out.push_str(chunk);
            continue;
        }
        expand_line(chunk, &lookup, &mut out)?;
    }
    Ok(out)
}

fn expand_line(
    line: &str,
    lookup: &impl Fn(&str) -> Option<String>,
    out: &mut String,
) -> Result<(), ConfigError> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && line[i + 1..].starts_with("${") {
            out.push_str("${");
            i += 3;
            continue;
        }
        if line[i..].starts_with("${")
            && let Some(close_rel) = line[i + 2..].find('}')
        {
            let expr = &line[i + 2..i + 2 + close_rel];
            let (name, default) = match expr.split_once(":-") {
                Some((n, d)) => (n.trim(), Some(d)),
                None => (expr.trim(), None),
            };
            if is_env_name(name) {
                match lookup(name) {
                    Some(val) => out.push_str(&val),
                    None => match default {
                        Some(d) => out.push_str(d),
                        None => {
                            return Err(ConfigError::Semantic(format!(
                                "Environment variable '{name}' referenced in config.yml is not set"
                            )));
                        }
                    },
                }
                i += 2 + close_rel + 1;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(())
}

fn is_env_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

const KNOWN_TOP_KEYS: &[&str] = &[
    "bind",
    "maxPlayers",
    "ping",
    "dimension",
    "gameMode",
    "secureProfile",
    "brandName",
    "joinMessage",
    "bossBar",
    "title",
    "playerList",
    "headerAndFooter",
    "actionBar",
    "infoForwarding",
    "floodgate",
    "fetchPlayerSkins",
    "readTimeout",
    "debugLevel",
    "logPlayersIp",
    "logFile",
    "workerThreads",
    "netty",
    "traffic",
    "spawn",
    "world",
    "player",
    "keepAliveInterval",
    "compression",
    "npcs",
    "holograms",
    "menus",
    "allowUnsupportedVersions",
    "connection",
    "acceptTransfers",
    "commands",
    "luckperms",
    "scoreboard-teams",
    "scoreboardTeams",
    "scoreboard",
    "joinItems",
    "hotbar",
    "messages",
    "strictConfig",
];

fn known_section_keys(section: &str) -> Option<&'static [&'static str]> {
    Some(match section {
        "bind" => &["ip", "port"],
        "ping" => &[
            "description",
            "version",
            "protocol",
            "favicon",
            "replyToStatus",
            "showOnlinePlayerCount",
        ],
        "brandName" => &["enable", "content"],
        "joinMessage" => &["enable", "text"],
        "bossBar" => &["enable", "text", "health", "color", "division"],
        "title" => &["enable", "title", "subtitle", "fadeIn", "stay", "fadeOut"],
        "playerList" => &["enable", "username", "self"],
        "headerAndFooter" => &["enable", "header", "footer"],
        "actionBar" => &["enable", "text"],
        "infoForwarding" => &["type", "secret", "tokens"],
        "floodgate" => &[
            "enable",
            "enabled",
            "keyFile",
            "key-file",
            "trustedPeers",
            "trusted-peers",
            "usernamePrefix",
            "username-prefix",
            "replaceSpaces",
            "replace-spaces",
            "education",
            "educationUsernamePrefix",
            "education-username-prefix",
            "educationUuidLegacy",
            "education-uuid-legacy",
        ],
        "traffic" => &[
            "enable",
            "maxPacketSize",
            "interval",
            "maxPacketRate",
            "maxPacketBytesRate",
        ],
        "spawn" => &["x", "y", "z", "yaw", "pitch"],
        "world" => &[
            "viewDistance",
            "hardcore",
            "time",
            "lockTime",
            "minY",
            "voidTeleport",
            "voidMessage",
            "schematic",
            "schematicFile",
            "border",
            "pickItems",
        ],
        "player" => &[
            "flying",
            "allowFlight",
            "flyingSpeed",
            "entityId",
            "seeOthers",
            "reducedDebugInfo",
            "tabSelf",
        ],
        "compression" => &["threshold", "level"],
        "connection" => &["allowUnsupportedVersions", "compactJoin"],
        "commands" => &["spawn", "fly", "flySpeed", "transfer"],
        "luckperms" => &[
            "enable",
            "tabFormat",
            "channel",
            "placeholdersChannel",
            "secret",
            "maxAgeMs",
        ],
        "scoreboard-teams" | "scoreboardTeams" => &[
            "enable",
            "enabled",
            "case-sensitive-sorting",
            "caseSensitiveSorting",
            "sorting-types",
            "sortingTypes",
        ],
        "scoreboard" => &[
            "enable",
            "enabled",
            "toggleCommand",
            "toggle-command",
            "refreshSeconds",
            "refresh-seconds",
            "hiddenByDefault",
            "hidden-by-default",
            "boards",
            "scoreboards",
        ],
        "joinItems" | "hotbar" => &["enable", "locked", "items"],
        "messages" => &[
            "serverFull",
            "alreadyConnected",
            "missingProfile",
            "timedOut",
            "unsupportedVersion",
            "transfersDisabled",
            "invalidHandshake",
            "invalidUsername",
            "proxyRequired",
            "velocityRequired",
            "velocityVerifyFailed",
            "modernForwardingVersion",
            "bungeeGuardInvalid",
            "floodgateVerifyFailed",
            "floodgateTransportMismatch",
            "floodgateIdentityMismatch",
        ],
        _ => return None,
    })
}

/// Inspect the parsed config mapping for unknown keys. Logs warnings by default,
/// or returns `Err` when `strict` is enabled (`strictConfig: true` / `HOLLOW_STRICT_CONFIG=true`).
pub(super) fn check_unknown_keys(
    conf: &serde_norway::Value,
    strict: bool,
) -> Result<Vec<String>, ConfigError> {
    let mut unknown = Vec::new();
    let Some(map) = conf.as_mapping() else {
        return Ok(unknown);
    };
    for (k, v) in map {
        let Some(top) = k.as_str() else { continue };
        if !KNOWN_TOP_KEYS.contains(&top) {
            unknown.push(top.to_string());
            continue;
        }
        if let Some(allowed) = known_section_keys(top)
            && let Some(sub) = v.as_mapping()
        {
            for (sk, _) in sub {
                if let Some(sub_key) = sk.as_str()
                    && !allowed.contains(&sub_key)
                {
                    unknown.push(format!("{top}.{sub_key}"));
                }
            }
        }
    }
    if !unknown.is_empty() {
        if strict {
            return Err(ConfigError::Semantic(format!(
                "Unknown config key(s) with strictConfig enabled: {}",
                unknown.join(", ")
            )));
        }
        for key in &unknown {
            log::warning(format!(
                "Unknown config key '{key}' in config.yml (possible typo)"
            ));
        }
    }
    Ok(unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_env_vars_defaults_and_escapes() {
        let yaml = "# comment ${MISSING}\nbind:\n  port: ${PORT:-25567}\nsecret: \"${SEC}\"\nlit: \"\\${KEEP}\"\n";
        let out = expand_env_vars_with(yaml, |k| (k == "SEC").then(|| "s3cr3t".into())).unwrap();
        assert!(out.contains("port: 25567"));
        assert!(out.contains("secret: \"s3cr3t\""));
        assert!(out.contains("lit: \"${KEEP}\""));
        assert!(out.contains("# comment ${MISSING}"));
    }

    #[test]
    fn errors_on_unset_env_var_without_default() {
        let err = expand_env_vars_with("secret: ${NO_SUCH_VAR}\n", |_| None).unwrap_err();
        assert!(err.to_string().contains("NO_SUCH_VAR"));
    }

    #[test]
    fn detects_unknown_keys_and_enforces_strict() {
        let val: serde_norway::Value =
            serde_norway::from_str("bind:\n  prot: 25567\ntypoTop: true\n").unwrap();
        let found = check_unknown_keys(&val, false).unwrap();
        assert_eq!(found, vec!["bind.prot", "typoTop"]);
        assert!(check_unknown_keys(&val, true).is_err());
    }
}
