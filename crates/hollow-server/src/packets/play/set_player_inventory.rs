// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use crate::packets::play::slot;

pub struct PacketSetPlayerInventory {
    pub slot: i32,
    pub item_id: i32,
}

impl PacketOut for PacketSetPlayerInventory {
    fn encode(&self, buf: &mut ByteMessage, _version: Version) {
        buf.write_var_int(self.slot);
        slot::write_plain_slot(buf, self.item_id);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SetPlayerInventory
    }
}
