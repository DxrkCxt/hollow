// SPDX-License-Identifier: GPL-3.0-only

//! Clientbound Set Center Chunk. Chunks outside this window are ignored.

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketSetCenterChunk {
    pub chunk_x: i32,
    pub chunk_z: i32,
}

impl PacketOut for PacketSetCenterChunk {
    fn encode(&self, buf: &mut ByteMessage, _version: Version) {
        buf.write_var_int(self.chunk_x);
        buf.write_var_int(self.chunk_z);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SetCenterChunk
    }
}
