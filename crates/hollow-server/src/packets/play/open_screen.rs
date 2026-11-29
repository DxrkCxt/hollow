// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};
use hollow_text::Component;

pub struct PacketOpenScreen {
    pub window_id: i32,
    pub rows: i32,
    pub title: Component,
}

impl PacketOut for PacketOpenScreen {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        let rows = self.rows.clamp(1, 6);
        if version.more_or_equal(Version::V1_21_2) {
            buf.write_var_int(self.window_id);
        } else {
            buf.write_u8(self.window_id as u8);
        }
        if version.more_or_equal(Version::V1_14) {
            buf.write_var_int(rows - 1); // generic_9xN
            hollow_text::write_component(buf, &self.title, version);
        } else if version.less(Version::V1_8) {
            // 1.7: inventory_type (0 = chest), legacy title (max 32 chars), slot count, use_provided_title
            buf.write_u8(0);
            let title: String = hollow_text::legacy::serialize_section(&self.title)
                .chars()
                .take(32)
                .collect();
            buf.write_string(&title);
            buf.write_u8((rows * 9) as u8);
            buf.write_bool(true);
        } else {
            buf.write_string("minecraft:chest");
            hollow_text::write_component(buf, &self.title, version);
            buf.write_u8((rows * 9) as u8);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::OpenScreen
    }
}
