// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

use aes_gcm::{Aes128Gcm, KeyInit};

use super::ConfigError;
use super::yaml::{get_bool, get_str, get_string_list};

/// An exact IP address or CIDR subnet allowed to supply Floodgate handshakes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrustedPeer {
    V4 { network: u32, mask: u32 },
    V6 { network: u128, mask: u128 },
}

impl TrustedPeer {
    pub(crate) fn parse(raw: &str) -> Result<Self, ConfigError> {
        let trimmed = raw.trim();
        let (addr_str, prefix) = match trimmed.split_once('/') {
            Some((a, p)) => (a.trim(), Some(p.trim())),
            None => (trimmed, None),
        };
        let ip = addr_str.parse::<IpAddr>().map_err(|_| {
            ConfigError::Semantic(
                "floodgate.trustedPeers expects IP addresses or CIDR ranges".into(),
            )
        })?;
        match ip.to_canonical() {
            IpAddr::V4(v4) => {
                let bits = match prefix {
                    Some(p) => p.parse::<u32>().ok().filter(|&b| b <= 32).ok_or_else(|| {
                        ConfigError::Semantic(format!(
                            "invalid IPv4 CIDR prefix in floodgate.trustedPeers: '{trimmed}'"
                        ))
                    })?,
                    None => 32,
                };
                let mask = if bits == 0 {
                    0
                } else {
                    u32::MAX << (32 - bits)
                };
                Ok(Self::V4 {
                    network: u32::from(v4) & mask,
                    mask,
                })
            }
            IpAddr::V6(v6) => {
                let bits = match prefix {
                    Some(p) => p.parse::<u32>().ok().filter(|&b| b <= 128).ok_or_else(|| {
                        ConfigError::Semantic(format!(
                            "invalid IPv6 CIDR prefix in floodgate.trustedPeers: '{trimmed}'"
                        ))
                    })?,
                    None => 128,
                };
                let mask = if bits == 0 {
                    0
                } else {
                    u128::MAX << (128 - bits)
                };
                Ok(Self::V6 {
                    network: u128::from(v6) & mask,
                    mask,
                })
            }
        }
    }

    pub(crate) fn matches(self, peer: IpAddr) -> bool {
        match (self, peer.to_canonical()) {
            (Self::V4 { network, mask }, IpAddr::V4(v4)) => (u32::from(v4) & mask) == network,
            (Self::V6 { network, mask }, IpAddr::V6(v6)) => (u128::from(v6) & mask) == network,
            _ => false,
        }
    }
}

impl From<IpAddr> for TrustedPeer {
    fn from(ip: IpAddr) -> Self {
        match ip.to_canonical() {
            IpAddr::V4(v4) => Self::V4 {
                network: u32::from(v4),
                mask: u32::MAX,
            },
            IpAddr::V6(v6) => Self::V6 {
                network: u128::from(v6),
                mask: u128::MAX,
            },
        }
    }
}

impl From<Ipv4Addr> for TrustedPeer {
    fn from(v4: Ipv4Addr) -> Self {
        Self::from(IpAddr::V4(v4))
    }
}

impl From<Ipv6Addr> for TrustedPeer {
    fn from(v6: Ipv6Addr) -> Self {
        Self::from(IpAddr::V6(v6))
    }
}

pub struct FloodgateSettings {
    pub(crate) cipher: Aes128Gcm,
    pub(crate) trusted_peers: Box<[TrustedPeer]>,
    pub(crate) username_prefix: String,
    pub(crate) replace_spaces: bool,
    pub(crate) education: bool,
    pub(crate) education_prefix: String,
    pub(crate) education_uuid_legacy: bool,
}

impl FloodgateSettings {
    pub(crate) fn trusts_peer(&self, peer: IpAddr) -> bool {
        self.trusted_peers.iter().any(|entry| entry.matches(peer))
    }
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
        .map(|value| TrustedPeer::parse(value))
        .collect::<Result<Box<[_]>, _>>()?;
    if trusted_peers.is_empty() {
        return Err(ConfigError::Semantic(
            "floodgate.enable requires at least one IP or CIDR in floodgate.trustedPeers".into(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_peer_matches_exact_ips_and_cidr_subnets() {
        let exact = TrustedPeer::parse("172.20.0.14").unwrap();
        assert!(exact.matches("172.20.0.14".parse().unwrap()));
        assert!(exact.matches("::ffff:172.20.0.14".parse().unwrap()));
        assert!(!exact.matches("172.20.0.15".parse().unwrap()));

        let v4_net = TrustedPeer::parse("172.20.0.0/16").unwrap();
        assert!(v4_net.matches("172.20.0.14".parse().unwrap()));
        assert!(v4_net.matches("172.20.255.254".parse().unwrap()));
        assert!(v4_net.matches("::ffff:172.20.1.5".parse().unwrap()));
        assert!(!v4_net.matches("172.21.0.1".parse().unwrap()));

        let v6_net = TrustedPeer::parse("fd00:1234::/32").unwrap();
        assert!(v6_net.matches("fd00:1234::abcd".parse().unwrap()));
        assert!(!v6_net.matches("fd00:5678::1".parse().unwrap()));

        let any_v4 = TrustedPeer::parse("0.0.0.0/0").unwrap();
        assert!(any_v4.matches("192.0.2.1".parse().unwrap()));

        assert!(TrustedPeer::parse("172.20.0.0/33").is_err());
        assert!(TrustedPeer::parse("fd00::/129").is_err());
        assert!(TrustedPeer::parse("not-an-ip").is_err());
    }
}
