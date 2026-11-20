// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::io::Read;
use std::net::IpAddr;
use std::path::Path;

use aes_gcm::{Aes128Gcm, KeyInit};

use super::ConfigError;
use super::yaml::{get_bool, get_str, get_string_list};

pub struct FloodgateSettings {
    pub(crate) cipher: Aes128Gcm,
    pub(crate) trusted_peers: Box<[IpAddr]>,
    pub(crate) username_prefix: String,
    pub(crate) replace_spaces: bool,
    pub(crate) education: bool,
    pub(crate) education_prefix: String,
    pub(crate) education_uuid_legacy: bool,
}

pub(super) fn parse_floodgate(
    conf: &serde_norway::Value,
    root: &Path,
) -> Result<Option<FloodgateSettings>, ConfigError> {
    if !get_bool(conf, &["floodgate", "enable"], false) {
        return Ok(None);
    }

    let trusted_peers = get_string_list(conf, &["floodgate", "trustedPeers"], &[])
        .iter()
        .map(|value| {
            value
                .trim()
                .parse::<IpAddr>()
                .map(|address| address.to_canonical())
                .map_err(|_| {
                    ConfigError::Semantic("floodgate.trustedPeers expects IP addresses".into())
                })
        })
        .collect::<Result<Box<[_]>, _>>()?;
    if trusted_peers.is_empty() {
        return Err(ConfigError::Semantic(
            "floodgate.enable requires at least one IP in floodgate.trustedPeers".into(),
        ));
    }

    let username_prefix = get_str(conf, &["floodgate", "usernamePrefix"], ".");
    let education_prefix = get_str(conf, &["floodgate", "educationUsernamePrefix"], "+");
    for (name, prefix) in [
        ("usernamePrefix", username_prefix),
        ("educationUsernamePrefix", education_prefix),
    ] {
        if prefix.encode_utf16().count() >= 16 || prefix.chars().any(char::is_control) {
            return Err(ConfigError::Semantic(format!(
                "floodgate.{name} needs fewer than 16 UTF-16 code units and no control characters"
            )));
        }
    }

    let path = root.join(get_str(conf, &["floodgate", "keyFile"], "key.pem"));
    let mut key = Vec::with_capacity(17);
    File::open(&path)
        .and_then(|file| file.take(17).read_to_end(&mut key))
        .map_err(|error| {
            ConfigError::Semantic(format!(
                "cannot read Floodgate key file {}: {error}",
                path.display(),
            ))
        })?;
    let cipher = Aes128Gcm::new_from_slice(&key).map_err(|_| {
        ConfigError::Semantic("Floodgate key file must contain 16 raw bytes".into())
    })?;

    Ok(Some(FloodgateSettings {
        cipher,
        trusted_peers,
        username_prefix: username_prefix.to_owned(),
        replace_spaces: get_bool(conf, &["floodgate", "replaceSpaces"], true),
        education: get_bool(conf, &["floodgate", "education"], false),
        education_prefix: education_prefix.to_owned(),
        education_uuid_legacy: get_bool(conf, &["floodgate", "educationUuidLegacy"], false),
    }))
}
