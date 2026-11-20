// SPDX-License-Identifier: GPL-3.0-only

//! Clientbound Player Info Remove (1.19.3+). Older clients use
//! [`super::player_info::PacketPlayerInfo`] with `remove: true`.

use uuid::Uuid;

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

#[derive(Clone, Debug)]
pub struct PacketPlayerInfoRemove {
    pub uuid: Uuid,
    pub username: String,
}

impl PacketOut for PacketPlayerInfoRemove {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.more_or_equal(Version::V1_19_3) {
            buf.write_var_int(1);
            buf.write_uuid(self.uuid);
            return;
        }
        // Should not be sent below 1.19.3 (caller uses PacketPlayerInfo instead).
        if version.less(Version::V1_8) {
            buf.write_string(&self.username);
            buf.write_bool(false);
            buf.write_i16(0);
        } else {
            buf.write_var_int(4);
            buf.write_var_int(1);
            buf.write_uuid(self.uuid);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::PlayerInfoRemove
    }
}
