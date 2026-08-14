// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketCloseScreen {
    pub window_id: i32,
}

impl PacketOut for PacketCloseScreen {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.more_or_equal(Version::V1_21_2) {
            buf.write_var_int(self.window_id);
        } else {
            buf.write_u8(self.window_id as u8);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::CloseScreen
    }
}
