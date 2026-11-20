// SPDX-License-Identifier: GPL-3.0-only

use std::borrow::Cow;
use std::net::IpAddr;

use aes_gcm::{Nonce, aead::AeadInPlace};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::configuration::FloodgateSettings;

const IDENTIFIER: &str = "^Floodgate^";
const HEADER: &str = "^Floodgate^>";
const MAX_CIPHERTEXT: usize = 4096;
const EDUCATION_UUID_MSB: u64 = 0x0000_0001_0000_0001;

pub(crate) struct FloodgateIdentity {
    pub(crate) username: String,
    pub(crate) uuid: Uuid,
    pub(crate) address: IpAddr,
    pub(crate) from_proxy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FloodgateError {
    Disabled,
    UntrustedSource,
    InvalidPayload,
    EducationDisabled,
}

pub(crate) fn floodgate_handshake<'a>(
    settings: Option<&FloodgateSettings>,
    socket_peer: Option<IpAddr>,
    hostname: &'a str,
) -> Result<(Cow<'a, str>, Option<FloodgateIdentity>), FloodgateError> {
    let mut segments = hostname.split('\0');
    let host = segments.next().unwrap_or_default();
    if host.starts_with(IDENTIFIER) {
        return Err(FloodgateError::InvalidPayload);
    }
    let mut end = host.len();
    let mut payload = None;
    for segment in segments {
        let start = end;
        end += 1 + segment.len();
        if segment.starts_with(IDENTIFIER) {
            if host.is_empty() || payload.is_some() {
                return Err(FloodgateError::InvalidPayload);
            }
            payload = Some((segment, start, end));
        }
    }
    let Some((payload, start, end)) = payload else {
        return Ok((Cow::Borrowed(hostname), None));
    };

    let settings = settings.ok_or(FloodgateError::Disabled)?;
    if !socket_peer.is_some_and(|peer| settings.trusted_peers.contains(&peer.to_canonical())) {
        return Err(FloodgateError::UntrustedSource);
    }
    let plaintext = decrypt(settings, payload).ok_or(FloodgateError::InvalidPayload)?;
    let identity = authenticated_identity(settings, &plaintext)?;

    let mut cleaned = String::with_capacity(hostname.len() - (end - start));
    cleaned.push_str(&hostname[..start]);
    cleaned.push_str(&hostname[end..]);
    Ok((Cow::Owned(cleaned), Some(identity)))
}

fn decrypt(settings: &FloodgateSettings, envelope: &str) -> Option<Vec<u8>> {
    let (encoded_nonce, encoded_ciphertext) = envelope.strip_prefix(HEADER)?.split_once('!')?;
    if encoded_nonce.len() != 16 || encoded_ciphertext.len() > MAX_CIPHERTEXT.div_ceil(3) * 4 {
        return None;
    }
    let mut nonce = [0; 12];
    let nonce_len = STANDARD.decode_slice(encoded_nonce, &mut nonce).ok()?;
    let mut data = STANDARD.decode(encoded_ciphertext).ok()?;
    if nonce_len != nonce.len() || !(17..=MAX_CIPHERTEXT).contains(&data.len()) {
        return None;
    }
    settings
        .cipher
        .decrypt_in_place(&Nonce::from(nonce), b"", &mut data)
        .ok()?;
    Some(data)
}

fn authenticated_identity(
    settings: &FloodgateSettings,
    plaintext: &[u8],
) -> Result<FloodgateIdentity, FloodgateError> {
    let invalid = FloodgateError::InvalidPayload;
    let mut fields = std::str::from_utf8(plaintext)
        .map_err(|_| invalid)?
        .split('\0');
    let [
        Some(version),
        Some(name),
        Some(xuid),
        Some(device),
        Some(_language),
        Some(ui),
        Some(input),
        Some(ip),
        Some(link),
        Some(source),
        Some(subscribe_id),
        Some(_verify_code),
    ] = std::array::from_fn(|_| fields.next())
    else {
        return Err(invalid);
    };
    if version.is_empty()
        || name.is_empty()
        || name.chars().any(char::is_control)
        || [device, ui, input, subscribe_id]
            .iter()
            .any(|integer| integer.parse::<i32>().is_err())
    {
        return Err(invalid);
    }
    let address = ip.parse::<IpAddr>().map_err(|_| invalid)?;
    let from_proxy = match source {
        "0" => false,
        "1" => true,
        _ => return Err(invalid),
    };

    let education_tenant = match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (None, None, None, None) => None,
        (Some(flag @ ("0" | "1")), Some(tenant), Some(role), None)
            if role.parse::<i32>().is_ok() =>
        {
            (flag == "1").then_some(tenant)
        }
        _ => return Err(invalid),
    };

    let (uuid, prefix) = if let Some(tenant) = education_tenant {
        if !settings.education {
            return Err(FloodgateError::EducationDisabled);
        }
        let uuid = if settings.education_uuid_legacy {
            if tenant.is_empty() {
                return Err(invalid);
            }
            legacy_education_uuid(tenant, name)
        } else {
            let oid = Uuid::parse_str(xuid).map_err(|_| invalid)?;
            if oid.is_nil() {
                return Err(invalid);
            }
            education_uuid(oid)
        };
        (uuid, settings.education_prefix.as_str())
    } else {
        let xuid = xuid.parse::<i64>().map_err(|_| invalid)?;
        if xuid <= 0 {
            return Err(invalid);
        }
        (
            Uuid::from_u64_pair(0, xuid as u64),
            settings.username_prefix.as_str(),
        )
    };

    let (username, uuid) = if matches!(link, "" | "null") {
        (
            prefixed_name(prefix, name, settings.replace_spaces).ok_or(invalid)?,
            uuid,
        )
    } else {
        if !from_proxy || education_tenant.is_some() {
            return Err(invalid);
        }
        linked_profile(link, uuid).ok_or(invalid)?
    };
    Ok(FloodgateIdentity {
        username,
        uuid,
        address,
        from_proxy,
    })
}

fn prefixed_name(prefix: &str, raw: &str, replace_spaces: bool) -> Option<String> {
    let mut remaining = 16usize;
    let mut name = String::with_capacity((prefix.len() + raw.len()).min(16 * 3));
    for ch in prefix.chars().chain(raw.chars()) {
        let Some(next) = remaining.checked_sub(ch.len_utf16()) else {
            break;
        };
        name.push(if replace_spaces && ch == ' ' { '_' } else { ch });
        remaining = next;
    }
    (name.len() > prefix.len()).then_some(name)
}

fn linked_profile(link: &str, bedrock_uuid: Uuid) -> Option<(String, Uuid)> {
    let mut fields = link.split(';');
    let name = fields.next()?;
    let java_id = Uuid::parse_str(fields.next()?).ok()?;
    let bedrock_id = Uuid::parse_str(fields.next()?).ok()?;
    if fields.next().is_some()
        || java_id.is_nil()
        || bedrock_id != bedrock_uuid
        || !(1..=16).contains(&name.len())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    Some((name.to_owned(), java_id))
}

fn education_uuid(oid: Uuid) -> Uuid {
    let (upper, lower) = oid.as_u64_pair();
    // Keep the first 64 OID bits after skipping the UUID version and variant.
    let random = ((upper >> 16) << 16) | ((upper & 0x0fff) << 4) | ((lower >> 58) & 0x0f);
    Uuid::from_u64_pair(EDUCATION_UUID_MSB, random)
}

fn legacy_education_uuid(tenant: &str, name: &str) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(tenant.as_bytes());
    hasher.update(b":");
    hasher.update(name.as_bytes());
    let digest = hasher.finalize();
    let lower = u64::from_be_bytes(digest[..8].try_into().expect("SHA-256 has 32 bytes"));
    Uuid::from_u64_pair(EDUCATION_UUID_MSB, lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::{Aes128Gcm, KeyInit, aead::Aead};

    fn peer() -> IpAddr {
        "127.0.0.1".parse().unwrap()
    }

    fn settings(key: [u8; 16]) -> FloodgateSettings {
        FloodgateSettings {
            cipher: Aes128Gcm::new_from_slice(&key).unwrap(),
            trusted_peers: Box::new([peer()]),
            username_prefix: ".".into(),
            replace_spaces: true,
            education: false,
            education_prefix: "+".into(),
            education_uuid_legacy: false,
        }
    }

    #[test]
    fn decrypts_identity_and_preserves_other_forwarding_fields() {
        let bridge = settings([7; 16]);
        let plaintext = [
            "1.26.0",
            "Player One",
            "123456789",
            "1",
            "en_US",
            "0",
            "1",
            "192.0.2.1",
            "null",
            "1",
            "-1",
            "null",
        ]
        .join("\0");
        // Match Java's Floodgate envelope. This nonce is used only for this test vector.
        let nonce = [9; 12];
        let ciphertext = bridge
            .cipher
            .encrypt(&Nonce::from(nonce), plaintext.as_bytes())
            .unwrap();
        let hostname = format!(
            "lobby\0{HEADER}{}!{}\0forwarded-host\0profile-id\0[]",
            STANDARD.encode(nonce),
            STANDARD.encode(ciphertext),
        );
        let (cleaned, identity) =
            floodgate_handshake(Some(&bridge), Some(peer()), &hostname).unwrap();
        let identity = identity.unwrap();
        assert_eq!(cleaned, "lobby\0forwarded-host\0profile-id\0[]");
        assert_eq!(identity.username, ".Player_One");
        assert_eq!(identity.uuid, Uuid::from_u64_pair(0, 123_456_789));
        assert_eq!(identity.address.to_string(), "192.0.2.1");
        assert!(identity.from_proxy);
        assert!(matches!(
            floodgate_handshake(Some(&bridge), None, &hostname),
            Err(FloodgateError::UntrustedSource)
        ));
        assert!(matches!(
            floodgate_handshake(Some(&settings([8; 16])), Some(peer()), &hostname),
            Err(FloodgateError::InvalidPayload)
        ));
        assert!(matches!(
            floodgate_handshake(None, Some(peer()), &hostname),
            Err(FloodgateError::Disabled)
        ));
    }

    #[test]
    fn edu_payload_requires_the_opt_in_and_derives_the_modern_uuid() {
        let mut settings = settings([5; 16]);
        let plaintext = [
            "1.26.0",
            "Student",
            "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee",
            "1",
            "en_US",
            "0",
            "1",
            "198.51.100.2",
            "null",
            "1",
            "-1",
            "null",
            "1",
            "aad-tenant",
            "0",
        ]
        .join("\0");
        assert!(matches!(
            authenticated_identity(&settings, plaintext.as_bytes()),
            Err(FloodgateError::EducationDisabled)
        ));
        settings.education = true;
        let identity = authenticated_identity(&settings, plaintext.as_bytes()).unwrap();
        assert_eq!(identity.username, "+Student");
        assert_eq!(
            identity.uuid.to_string(),
            "00000001-0000-0001-aaaa-aaaabbbbccc3",
        );
    }

    #[test]
    fn legacy_education_uuid_matches_upstream_known_vectors() {
        // Published EduGeyser EducationUuidTest vectors.
        assert_eq!(
            legacy_education_uuid("contoso", "alice").to_string(),
            "00000001-0000-0001-2efe-3e68242fd6a0",
        );
        assert_eq!(
            legacy_education_uuid("contoso", "bob").to_string(),
            "00000001-0000-0001-c2d8-72e7a929f7fb",
        );
    }
}
