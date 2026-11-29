// SPDX-License-Identifier: GPL-3.0-only

//! Named-entity / spawn-player (1.7–1.20.1). 1.20.2+ uses [`super::spawn_entity`].

use uuid::Uuid;

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketSpawnPlayer {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

impl PacketOut for PacketSpawnPlayer {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_var_int(self.entity_id);
        if version.less(Version::V1_8) {
            let uuid_str = if version.more_or_equal(Version::V1_7_6) {
                self.uuid.hyphenated().to_string()
            } else {
                self.uuid.simple().to_string()
            };
            buf.write_string(&uuid_str);
            buf.write_string(&self.name);
            if version.more_or_equal(Version::V1_7_6) {
                buf.write_var_int(0); // property count
            }
            write_fixed_pos(buf, self.x, self.y, self.z);
            buf.write_u8(to_angle(self.yaw));
            buf.write_u8(to_angle(self.pitch));
            buf.write_i16(0); // current item
            buf.write_u8(0x7F); // metadata end
            return;
        }
        buf.write_uuid(self.uuid);
        if version.less(Version::V1_9) {
            write_fixed_pos(buf, self.x, self.y, self.z);
        } else {
            buf.write_f64(self.x);
            buf.write_f64(self.y);
            buf.write_f64(self.z);
        }
        buf.write_u8(to_angle(self.yaw));
        buf.write_u8(to_angle(self.pitch));
        if version.less(Version::V1_15) {
            if version.less(Version::V1_9) {
                buf.write_i16(0);
                buf.write_u8(0x7F); // 1.8 metadata terminator
            } else {
                buf.write_u8(0xFF); // 1.9–1.14 metadata terminator
            }
        }
        // 1.15–1.20.1: no metadata on this packet
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SpawnPlayer
    }
}

fn write_fixed_pos(buf: &mut ByteMessage, x: f64, y: f64, z: f64) {
    buf.write_i32((x * 32.0) as i32);
    buf.write_i32((y * 32.0) as i32);
    buf.write_i32((z * 32.0) as i32);
}

pub fn to_angle(deg: f32) -> u8 {
    ((deg.rem_euclid(360.0) / 360.0) * 256.0) as u8
}
