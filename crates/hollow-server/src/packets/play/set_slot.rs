// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use crate::packets::play::slot;
use crate::placeholders::Placeholders;

pub struct PacketSetSlot<'a> {
    pub window_id: i32,
    pub slot: i16,
    pub material: Option<&'a str>,
    pub amount: i32,
    pub name: &'a str,
    pub lore: &'a [String],
    pub placeholders: &'a Placeholders,
}

impl PacketOut for PacketSetSlot<'_> {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.more_or_equal(Version::V1_21_2) {
            buf.write_var_int(self.window_id);
        } else {
            buf.write_u8(self.window_id as u8);
        }
        if version.more_or_equal(Version::V1_17_1) {
            buf.write_var_int(1);
        }
        buf.write_i16(self.slot);
        match self.material {
            Some(mat) => slot::write_named_slot(
                buf,
                version,
                mat,
                self.amount,
                self.name,
                self.lore,
                self.placeholders,
            ),
            None => slot::write_empty_slot(buf, version),
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SetSlot
    }
}
