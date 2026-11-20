// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketSetPlayerInventory {
    pub slot: i32,
    pub item_id: i32,
}

impl PacketOut for PacketSetPlayerInventory {
    fn encode(&self, buf: &mut ByteMessage, _version: Version) {
        buf.write_var_int(self.slot);
        buf.write_var_int(1); // stack count
        buf.write_var_int(self.item_id);
        buf.write_var_int(0); // added components
        buf.write_var_int(0); // removed components
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SetPlayerInventory
    }
}
