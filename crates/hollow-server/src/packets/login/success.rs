// SPDX-License-Identifier: GPL-3.0-only

use uuid::Uuid;

use hollow_data::ProfileProperty;
use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

#[derive(Clone, Debug, Default)]
pub struct PacketLoginSuccess {
    pub uuid: Uuid,
    pub username: String,
    pub properties: Vec<ProfileProperty>,
    /// 26.2+ `login_finished` session id (shared across players on this process).
    pub session_id: Uuid,
}

impl PacketOut for PacketLoginSuccess {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.more_or_equal(Version::V1_16) {
            buf.write_uuid(self.uuid);
        } else if version.more_or_equal(Version::V1_7_6) {
            buf.write_string(&self.uuid.to_string());
        } else {
            buf.write_string(&self.uuid.to_string().replace('-', ""));
        }
        buf.write_string(&self.username);
        if version.more_or_equal(Version::V1_19) {
            buf.write_var_int(self.properties.len() as i32);
            for prop in &self.properties {
                buf.write_string(&prop.name);
                buf.write_string(&prop.value);
                match &prop.signature {
                    Some(sig) => {
                        buf.write_bool(true);
                        buf.write_string(sig);
                    }
                    None => buf.write_bool(false),
                }
            }
        }
        if version.from_to(Version::V1_20_5, Version::V1_21) {
            buf.write_bool(true);
        }
        // 26.2 login_finished: Game Profile + Session ID (UUID).
        if version.more_or_equal(Version::V26_2) {
            buf.write_uuid(self.session_id);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::LoginSuccess
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v26_2_appends_session_uuid() {
        let packet = PacketLoginSuccess {
            uuid: Uuid::nil(),
            username: "Steve".into(),
            properties: Vec::new(),
            session_id: Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888),
        };
        let mut with = ByteMessage::new();
        packet.encode(&mut with, Version::V26_2);
        let mut without = ByteMessage::new();
        packet.encode(&mut without, Version::V26_1);
        let a = with.to_byte_array();
        let b = without.to_byte_array();
        assert_eq!(a.len(), b.len() + 16);
        assert_eq!(&a[..b.len()], b.as_slice());
        assert_eq!(
            &a[b.len()..],
            &Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888)
                .as_u128()
                .to_be_bytes()
        );
    }
}
