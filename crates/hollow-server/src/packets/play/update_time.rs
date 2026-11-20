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
        if version.more_or_equal(Version::V26_1) {
            // 26.1+ replaced time-of-day + bool with a clock-state map.
            let advancing = self.time_of_day >= 0;
            buf.write_var_int(1);
            buf.write_var_int(0); // holder reference: overworld clock
            buf.write_var_long(self.world_age.abs());
            buf.write_f32(0.0);
            buf.write_f32(if advancing { 1.0 } else { 0.0 });
        } else {
            buf.write_i64(self.time_of_day);
            if version.more_or_equal(Version::V1_21_2) {
                buf.write_bool(self.time_of_day >= 0);
            }
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::UpdateTime
    }
}
