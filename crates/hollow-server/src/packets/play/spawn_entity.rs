// SPDX-License-Identifier: GPL-3.0-only

use uuid::Uuid;

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use super::spawn_player::to_angle;

pub struct PacketSpawnEntity {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub entity_type: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
}

impl PacketOut for PacketSpawnEntity {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_var_int(self.entity_id);
        buf.write_uuid(self.uuid);
        buf.write_var_int(self.entity_type);
        buf.write_f64(self.x);
        buf.write_f64(self.y);
        buf.write_f64(self.z);
        // 1.21.9+: velocity is LpVec3 *before* the angles. Writing the old
        // pitch/yaw/floats here leaves a trail of 0x00 bytes; the client
        // reads those as bundle_delimiter and waits forever for the bundle
        // to close ("Joining world...").
        if version.more_or_equal(Version::V1_21_9) {
            write_lp_vec3(buf, 0.0, 0.0, 0.0);
            buf.write_u8(to_angle(self.pitch));
            buf.write_u8(to_angle(self.yaw));
            buf.write_u8(to_angle(self.head_yaw));
            buf.write_var_int(0);
            return;
        }
        buf.write_u8(to_angle(self.pitch));
        buf.write_u8(to_angle(self.yaw));
        buf.write_u8(to_angle(self.head_yaw));
        buf.write_var_int(0); // data
        buf.write_i16(0);
        buf.write_i16(0);
        buf.write_i16(0);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::SpawnEntity
    }
}

/// `minecraft:player` entity type id for 1.20.2+.
pub fn player_entity_type(version: Version) -> i32 {
    if version.more_or_equal(Version::V26_3) {
        159
    } else if version.more_or_equal(Version::V26_2) {
        156
    } else if version.more_or_equal(Version::V1_21_11) {
        155
    } else if version.more_or_equal(Version::V1_21_9) {
        151
    } else if version.more_or_equal(Version::V1_21_6) {
        149
    } else if version.more_or_equal(Version::V1_21_4) {
        148
    } else if version.more_or_equal(Version::V1_21_2) {
        147
    } else if version.more_or_equal(Version::V1_20_5) {
        128
    } else if version.more_or_equal(Version::V1_20_3) {
        124
    } else {
        122
    }
}

/// Mojang `writeLpVec3`. Zero (or near-zero) is a single `0x00` byte.
fn write_lp_vec3(buf: &mut ByteMessage, x: f64, y: f64, z: f64) {
    let sx = sanitize_lp(x);
    let sy = sanitize_lp(y);
    let sz = sanitize_lp(z);
    let max = sx.abs().max(sy.abs()).max(sz.abs());
    if max < 3.051_944_088_384_301e-5 {
        buf.write_u8(0);
        return;
    }
    let scale = max.ceil() as i64;
    let scale_too_wide = (scale & 3) != scale;
    let scale_bits = if scale_too_wide {
        (scale & 3) | 4
    } else {
        scale
    };
    let packed = scale_bits
        | (pack_lp(sx / scale as f64) << 3)
        | (pack_lp(sy / scale as f64) << 18)
        | (pack_lp(sz / scale as f64) << 33);
    buf.write_u8(packed as u8);
    buf.write_u8((packed >> 8) as u8);
    buf.write_i32((packed >> 16) as i32);
    if scale_too_wide {
        buf.write_var_int((scale >> 2) as i32);
    }
}

fn sanitize_lp(d: f64) -> f64 {
    if !d.is_finite() {
        return 0.0;
    }
    d.clamp(-1.717_986_918_3e10, 1.717_986_918_3e10)
}

fn pack_lp(d: f64) -> i64 {
    ((d * 0.5 + 0.5) * 32766.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn pkt() -> PacketSpawnEntity {
        PacketSpawnEntity {
            entity_id: 1001,
            uuid: Uuid::nil(),
            entity_type: 156,
            x: 2.5,
            y: 400.0,
            z: 0.5,
            yaw: 90.0,
            pitch: 0.0,
            head_yaw: 90.0,
        }
    }

    #[test]
    fn v26_2_writes_lpvec3_before_angles() {
        let mut buf = ByteMessage::new();
        pkt().encode(&mut buf, Version::V26_2);
        let bytes = buf.as_read_slice();
        // varint id (2 bytes for 1001) + uuid 16 + varint type + 3*8 xyz
        let mut i = 0;
        // skip varint entity id
        while bytes[i] & 0x80 != 0 {
            i += 1;
        }
        i += 1;
        i += 16; // uuid
        while bytes[i] & 0x80 != 0 {
            i += 1;
        }
        i += 1; // type
        i += 24; // xyz
        assert_eq!(bytes[i], 0, "zero velocity is a single 0x00 LpVec3");
        i += 1;
        assert_eq!(bytes[i], to_angle(0.0));
        assert_eq!(bytes[i + 1], to_angle(90.0));
        assert_eq!(bytes[i + 2], to_angle(90.0));
        assert_eq!(bytes[i + 3], 0, "data varint 0");
        assert_eq!(i + 4, bytes.len(), "no leftover velocity floats");
    }

    #[test]
    fn v1_21_9_writes_lpvec3_before_angles_and_v1_21_7_writes_short_velocity() {
        let mut modern = ByteMessage::new();
        pkt().encode(&mut modern, Version::V1_21_9);
        let mut v26 = ByteMessage::new();
        pkt().encode(&mut v26, Version::V26_2);
        assert_eq!(modern.as_read_slice(), v26.as_read_slice());

        let mut legacy = ByteMessage::new();
        pkt().encode(&mut legacy, Version::V1_21_7);
        // 1.21.7 writes 3x i16 (6 bytes) velocity after data instead of 1-byte LpVec3(0).
        assert_eq!(
            legacy.as_read_slice().len(),
            modern.as_read_slice().len() + 5
        );
    }
}
