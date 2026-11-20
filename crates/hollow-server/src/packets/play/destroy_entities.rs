// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketDestroyEntities {
    pub entity_ids: Vec<i32>,
}

impl PacketOut for PacketDestroyEntities {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.less(Version::V1_8) {
            buf.write_u8(self.entity_ids.len() as u8);
            for id in &self.entity_ids {
                buf.write_i32(*id);
            }
            return;
        }
        buf.write_var_int(self.entity_ids.len() as i32);
        for id in &self.entity_ids {
            buf.write_var_int(*id);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::DestroyEntities
    }
}
