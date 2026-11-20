// SPDX-License-Identifier: GPL-3.0-only

use hollow_data::Menu;
use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use crate::packets::play::slot;
use crate::placeholders::Placeholders;

pub struct PacketWindowItems<'a> {
    pub window_id: i32,
    pub menu: &'a Menu,
    pub placeholders: &'a Placeholders,
}

impl PacketOut for PacketWindowItems<'_> {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        let size = self.menu.size.clamp(9, 54) as i16;
        if version.more_or_equal(Version::V1_21_2) {
            buf.write_var_int(self.window_id);
        } else {
            buf.write_u8(self.window_id as u8);
        }
        if version.more_or_equal(Version::V1_17_1) {
            buf.write_var_int(1); // state id
        }
        if version.more_or_equal(Version::V1_17_1) {
            buf.write_var_int(size as i32);
        } else {
            buf.write_i16(size);
        }
        for slot in 0..size {
            if let Some(item) = self.menu.items.get(&slot) {
                slot::write_named_slot(
                    buf,
                    version,
                    &item.material,
                    item.amount,
                    &item.name,
                    &item.lore,
                    self.placeholders,
                );
            } else {
                slot::write_empty_slot(buf, version);
            }
        }
        if version.more_or_equal(Version::V1_17_1) {
            slot::write_empty_slot(buf, version); // carried
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::WindowItems
    }
}
