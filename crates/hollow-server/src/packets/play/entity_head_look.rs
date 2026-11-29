// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use super::spawn_player::to_angle;

pub struct PacketEntityHeadLook {
    pub entity_id: i32,
    pub yaw: f32,
}

impl PacketOut for PacketEntityHeadLook {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.less(Version::V1_8) {
            buf.write_i32(self.entity_id);
        } else {
            buf.write_var_int(self.entity_id);
        }
        buf.write_u8(to_angle(self.yaw));
    }

    fn kind(&self) -> PacketKind {
        PacketKind::EntityHeadLook
    }
}
