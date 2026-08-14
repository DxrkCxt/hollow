// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketUpdateTime {
    pub world_age: i64,
    pub time_of_day: i64,
}

impl PacketOut for PacketUpdateTime {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_i64(self.world_age);
        buf.write_i64(self.time_of_day);
        if version.more_or_equal(Version::V1_21_2) {
            buf.write_bool(true); // time advancing
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::UpdateTime
    }
}
