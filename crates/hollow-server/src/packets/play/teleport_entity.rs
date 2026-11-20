// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use super::spawn_player::to_angle;

pub struct PacketTeleportEntity {
    pub entity_id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    sync: bool,
}

impl PacketTeleportEntity {
    pub fn new(
        entity_id: i32,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        version: Version,
    ) -> Self {
        Self {
            entity_id,
            x,
            y,
            z,
            yaw,
            pitch,
            sync: version.more_or_equal(Version::V1_21_2),
        }
    }
}

impl PacketOut for PacketTeleportEntity {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if self.sync || version.more_or_equal(Version::V1_21_2) {
            buf.write_var_int(self.entity_id);
            let uses_position_path = version.more_or_equal(Version::V26_3);
            if uses_position_path {
                // PositionPath type 0 is a single, linearly interpolated position.
                buf.write_var_int(0);
            }
            buf.write_f64(self.x);
            buf.write_f64(self.y);
            buf.write_f64(self.z);
            if !uses_position_path {
                buf.write_f64(0.0);
                buf.write_f64(0.0);
                buf.write_f64(0.0);
            }
            buf.write_f32(self.yaw);
            buf.write_f32(self.pitch);
            buf.write_bool(true);
            return;
        }
        if version.less(Version::V1_8) {
            buf.write_i32(self.entity_id);
            buf.write_i32((self.x * 32.0) as i32);
            buf.write_i32((self.y * 32.0) as i32);
            buf.write_i32((self.z * 32.0) as i32);
            buf.write_u8(to_angle(self.yaw));
            buf.write_u8(to_angle(self.pitch));
            return;
        }
        buf.write_var_int(self.entity_id);
        if version.less(Version::V1_9) {
            buf.write_i32((self.x * 32.0) as i32);
            buf.write_i32((self.y * 32.0) as i32);
            buf.write_i32((self.z * 32.0) as i32);
        } else {
            buf.write_f64(self.x);
            buf.write_f64(self.y);
            buf.write_f64(self.z);
        }
        buf.write_u8(to_angle(self.yaw));
        buf.write_u8(to_angle(self.pitch));
        buf.write_bool(true);
    }

    fn kind(&self) -> PacketKind {
        if self.sync {
            PacketKind::EntityPositionSync
        } else {
            PacketKind::TeleportEntity
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v26_3_entity_sync_writes_a_linear_position_path() {
        let version = Version::V26_3;
        let packet = PacketTeleportEntity::new(12, 1.0, 2.0, 3.0, 10.0, 20.0, version);
        let mut wire = ByteMessage::new();
        assert_eq!(packet.kind(), PacketKind::EntityPositionSync);
        packet.encode(&mut wire, version);
        assert_eq!(wire.read_var_int().unwrap(), 12);
        assert_eq!(wire.read_var_int().unwrap(), 0); // linear path
        assert_eq!(wire.read_f64().unwrap(), 1.0);
        assert_eq!(wire.read_f64().unwrap(), 2.0);
        assert_eq!(wire.read_f64().unwrap(), 3.0);
        assert_eq!(wire.read_f32().unwrap(), 10.0);
        assert_eq!(wire.read_f32().unwrap(), 20.0);
        assert!(wire.read_bool().unwrap());
        assert_eq!(wire.readable_bytes(), 0);
    }
}
