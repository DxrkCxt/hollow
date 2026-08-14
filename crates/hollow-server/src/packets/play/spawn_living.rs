// SPDX-License-Identifier: GPL-3.0-only

//! Spawn Mob / Spawn Living Entity (1.8–1.18). Armor stands use this until 1.19.

use uuid::Uuid;

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use super::spawn_player::to_angle;

pub struct PacketSpawnLiving {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub entity_type: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub metadata: Vec<u8>,
}

impl PacketOut for PacketSpawnLiving {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_var_int(self.entity_id);
        if version.more_or_equal(Version::V1_9) {
            buf.write_uuid(self.uuid);
            buf.write_var_int(self.entity_type);
            buf.write_f64(self.x);
            buf.write_f64(self.y);
            buf.write_f64(self.z);
            buf.write_u8(to_angle(self.yaw));
            buf.write_u8(to_angle(self.pitch));
            buf.write_u8(to_angle(self.yaw));
            buf.write_var_int(0);
            buf.write_i16(0);
            buf.write_i16(0);
            buf.write_i16(0);
        } else {
            buf.write_u8(self.entity_type as u8);
            buf.write_i32((self.x * 32.0) as i32);
            buf.write_i32((self.y * 32.0) as i32);
            buf.write_i32((self.z * 32.0) as i32);
            buf.write_u8(to_angle(self.yaw));
            buf.write_u8(to_angle(self.pitch));
            buf.write_u8(to_angle(self.yaw));
            buf.write_i16(0);
            buf.write_i16(0);
            buf.write_i16(0);
        }
        if version.less(Version::V1_15) {
            buf.write_bytes(&self.metadata);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SpawnLiving
    }
}
