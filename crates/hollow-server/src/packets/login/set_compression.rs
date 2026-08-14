// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketSetCompression {
    pub threshold: i32,
}

impl PacketOut for PacketSetCompression {
    fn encode(&self, buf: &mut ByteMessage, _version: Version) {
        buf.write_var_int(self.threshold);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SetCompression
    }
}
