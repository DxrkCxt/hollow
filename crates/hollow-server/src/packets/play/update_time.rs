// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketUpdateTime {
    pub world_age: i64,
    pub time_of_day: i64,
    pub tick_day_time: bool,
}

impl PacketOut for PacketUpdateTime {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_i64(self.world_age);
        if version.more_or_equal(Version::V26_1) {
            // The embedded world_clock registries assign ID 0 to Overworld and 1 to The End.
            let tick_rate = if self.tick_day_time { 1.0 } else { 0.0 };
            buf.write_var_int(2);
            for clock_id in [0, 1] {
                buf.write_var_int(clock_id);
                buf.write_var_long(self.time_of_day);
                buf.write_f32(0.0);
                buf.write_f32(tick_rate);
            }
        } else if version.more_or_equal(Version::V1_21_2) {
            buf.write_i64(self.time_of_day);
            buf.write_bool(self.tick_day_time);
        } else {
            let time = if self.tick_day_time {
                self.time_of_day
            } else if self.time_of_day == 0 {
                // The legacy client uses the sign to detect frozen time. The next dawn is equivalent.
                -24_000
            } else {
                -self.time_of_day.saturating_abs()
            };
            buf.write_i64(time);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::UpdateTime
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_time_sends_configured_ticks_to_both_clocks() {
        for version in [Version::V26_1, Version::V26_2, Version::V26_3] {
            for (time, advancing, rate) in [(6_000, true, 1.0), (0, false, 0.0)] {
                let update = PacketUpdateTime {
                    world_age: 42,
                    time_of_day: time.into(),
                    tick_day_time: advancing,
                };
                let mut message = ByteMessage::new();
                update.encode(&mut message, version);
                assert_eq!(message.read_i64().unwrap(), 42, "{version:?}");
                assert_eq!(message.read_var_int().unwrap(), 2, "{version:?}");
                for id in [0, 1] {
                    assert_eq!(message.read_var_int().unwrap(), id, "{version:?}");
                    // Configured ticks fit in an i32 and have the same VarInt and VarLong encoding.
                    assert_eq!(message.read_var_int().unwrap(), time, "{version:?}");
                    assert_eq!(message.read_f32().unwrap(), 0.0, "{version:?}");
                    assert_eq!(message.read_f32().unwrap(), rate, "{version:?}");
                }
                assert_eq!(message.readable_bytes(), 0, "{version:?}");
            }
        }
    }

    #[test]
    fn update_time_uses_version_specific_freeze_encoding() {
        for (version, time_of_day, expected) in [
            (Version::V1_7_2, 6_000, -6_000),
            (Version::V1_21, 0, -24_000),
            (Version::V1_21_2, 6_000, 6_000),
            (Version::V1_21_11, 0, 0),
        ] {
            let update = PacketUpdateTime {
                world_age: 42,
                time_of_day,
                tick_day_time: false,
            };
            let mut message = ByteMessage::new();
            update.encode(&mut message, version);
            assert_eq!(message.read_i64().unwrap(), 42, "{version:?}");
            assert_eq!(message.read_i64().unwrap(), expected, "{version:?}");
            if version.more_or_equal(Version::V1_21_2) {
                assert!(!message.read_bool().unwrap(), "{version:?}");
            }
            assert_eq!(message.readable_bytes(), 0, "{version:?}");
        }
    }
}
