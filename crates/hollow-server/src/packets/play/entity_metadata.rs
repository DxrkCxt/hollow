// SPDX-License-Identifier: GPL-3.0-only

//! Clientbound Set Entity Metadata, plus helpers matching
//! https://minecraft.wiki/w/Java_Edition_protocol/Entity_metadata (26.2 layout).

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub struct PacketEntityMetadata {
    pub entity_id: i32,
    pub entries: Vec<u8>,
}

impl PacketOut for PacketEntityMetadata {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.less(Version::V1_8) {
            buf.write_i32(self.entity_id);
        } else {
            buf.write_var_int(self.entity_id);
        }
        buf.write_bytes(&self.entries);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::EntityMetadata
    }
}

/// Serializer type ids (not field indices).
struct Types {
    byte: i32,
    varint: i32,
    boolean: i32,
    opt_component: i32,
    component: i32,
    slot: i32,
    float: i32,
    vector3: i32,
    quaternion: i32,
}

fn types(version: Version) -> Types {
    // Vector3/Quaternion live at the end of the serializer table and shift
    // whenever a new variant type is inserted (ViaVersion EntityDataTypes*).
    let (float, vector3, quaternion) = if version.more_or_equal(Version::V26_1) {
        (3, 39, 40)
    } else if version.more_or_equal(Version::V1_21_11) {
        (3, 35, 36)
    } else if version.more_or_equal(Version::V1_21_9) {
        (3, 34, 35)
    } else if version.more_or_equal(Version::V1_21_5) {
        (3, 33, 34)
    } else if version.more_or_equal(Version::V1_20_5) {
        (3, 29, 30)
    } else if version.more_or_equal(Version::V1_19_4) {
        (3, 26, 27)
    } else if version.more_or_equal(Version::V1_19) {
        (3, 0, 0)
    } else {
        (2, 0, 0)
    };

    if version.more_or_equal(Version::V1_19) {
        Types {
            byte: 0,
            varint: 1,
            boolean: 8,
            opt_component: 6,
            component: 5,
            slot: 7,
            float,
            vector3,
            quaternion,
        }
    } else if version.more_or_equal(Version::V1_13) {
        Types {
            byte: 0,
            varint: 1,
            boolean: 7,
            opt_component: 5,
            component: 4,
            slot: 6,
            float,
            vector3,
            quaternion,
        }
    } else if version.more_or_equal(Version::V1_9) {
        Types {
            byte: 0,
            varint: 1,
            boolean: 6,
            opt_component: 3,
            component: 3,
            slot: 5,
            float: 2,
            vector3: 0,
            quaternion: 0,
        }
    } else {
        // 1.7–1.8: 0=byte, 1=short, 2=int, 3=float, 4=string, 5=slot
        Types {
            byte: 0,
            varint: 2,
            boolean: 0,
            opt_component: 4,
            component: 4,
            slot: 5,
            float: 3,
            vector3: 0,
            quaternion: 0,
        }
    }
}

pub struct MetaBuf {
    buf: ByteMessage,
    version: Version,
    types: Types,
}

impl MetaBuf {
    pub fn new(version: Version) -> Self {
        MetaBuf {
            buf: ByteMessage::new(),
            version,
            types: types(version),
        }
    }

    fn header(&mut self, index: u8, ty: i32) {
        if self.version.less(Version::V1_9) {
            self.buf.write_u8((ty as u8) << 5 | (index & 0x1F));
        } else {
            self.buf.write_u8(index);
            self.buf.write_var_int(ty);
        }
    }

    pub fn byte(&mut self, index: u8, value: u8) {
        self.header(index, self.types.byte);
        self.buf.write_u8(value);
    }

    pub fn varint(&mut self, index: u8, value: i32) {
        self.header(index, self.types.varint);
        if self.version.less(Version::V1_9) {
            self.buf.write_i32(value);
        } else {
            self.buf.write_var_int(value);
        }
    }

    pub fn float(&mut self, index: u8, value: f32) {
        self.header(index, self.types.float);
        self.buf.write_f32(value);
    }

    pub fn vector3(&mut self, index: u8, x: f32, y: f32, z: f32) {
        self.header(index, self.types.vector3);
        self.buf.write_f32(x);
        self.buf.write_f32(y);
        self.buf.write_f32(z);
    }

    pub fn quaternion(&mut self, index: u8, x: f32, y: f32, z: f32, w: f32) {
        self.header(index, self.types.quaternion);
        self.buf.write_f32(x);
        self.buf.write_f32(y);
        self.buf.write_f32(z);
        self.buf.write_f32(w);
    }

    pub fn bool(&mut self, index: u8, value: bool) {
        if self.version.less(Version::V1_9) {
            self.header(index, 0);
            self.buf.write_u8(u8::from(value));
            return;
        }
        self.header(index, self.types.boolean);
        self.buf.write_bool(value);
    }

    pub fn custom_name(&mut self, index: u8, text: &str) {
        let component = hollow_text::parse(text);
        if self.version.less(Version::V1_13) {
            let legacy = hollow_text::legacy::serialize_section(&component);
            if self.version.less(Version::V1_9) {
                self.header(index, 4);
                self.buf.write_string(&legacy);
            } else {
                self.header(index, 3);
                self.buf.write_string(&legacy);
            }
            return;
        }
        self.header(index, self.types.opt_component);
        self.buf.write_bool(true);
        hollow_text::write_component(&mut self.buf, &component, self.version);
    }

    pub fn text_component(&mut self, index: u8, text: &str) {
        let component = hollow_text::parse(text);
        self.header(index, self.types.component);
        hollow_text::write_component(&mut self.buf, &component, self.version);
        let _ = component;
    }

    pub fn finish(mut self) -> Vec<u8> {
        if self.version.less(Version::V1_9) {
            self.buf.write_u8(0x7F);
        } else {
            self.buf.write_u8(0xFF);
        }
        self.buf.to_byte_array()
    }

    pub fn inner_mut(&mut self) -> &mut ByteMessage {
        &mut self.buf
    }

    pub fn slot_header(&mut self, index: u8) {
        self.header(index, self.types.slot);
    }

    pub fn slot_type(&self) -> i32 {
        self.types.slot
    }

    pub fn version(&self) -> Version {
        self.version
    }
}

/// Invisible + custom-name-visible + no-gravity bits used by holograms.
pub const FLAG_INVISIBLE: u8 = 0x20;
pub const FLAG_GLOWING: u8 = 0x40;

/// Displayed skin parts bitmask enabling cape + jacket + sleeves + pants + hat.
pub const SKIN_PARTS_ALL: u8 = 0x7F;

/// Metadata index of `DATA_PLAYER_MODE_CUSTOMISATION` (Displayed Skin Parts).
/// Returns `None` on 1.7.x where outer skin layers did not exist.
pub fn player_skin_parts_index(version: Version) -> Option<u8> {
    if version.less(Version::V1_8) {
        None
    } else if version.less(Version::V1_9) {
        Some(10)
    } else if version.less(Version::V1_10) {
        Some(12)
    } else if version.less(Version::V1_14) {
        Some(13)
    } else if version.less(Version::V1_15) {
        Some(15)
    } else if version.less(Version::V1_17) {
        Some(16)
    } else if version.less(Version::V1_21_9) {
        Some(17)
    } else {
        // 1.21.9+ moved model customization to Avatar index 16 (main hand is 15).
        Some(16)
    }
}

/// Build an entity-metadata packet enabling all outer skin layers (`0x7F`) on a
/// player or NPC model, or `None` for 1.7.x clients.
pub fn player_skin_parts(entity_id: i32, version: Version) -> Option<PacketEntityMetadata> {
    let idx = player_skin_parts_index(version)?;
    let mut meta = MetaBuf::new(version);
    meta.byte(idx, SKIN_PARTS_ALL);
    Some(PacketEntityMetadata {
        entity_id,
        entries: meta.finish(),
    })
}

pub fn armor_stand_flag_index(version: Version) -> u8 {
    if version.less(Version::V1_9) {
        10
    } else if version.less(Version::V1_15) {
        11
    } else if version.less(Version::V1_17) {
        14
    } else {
        15
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modern_terminator_is_ff() {
        let m = MetaBuf::new(Version::V1_21);
        let bytes = m.finish();
        assert_eq!(*bytes.last().unwrap(), 0xFF);
    }

    #[test]
    fn legacy_terminator_is_7f() {
        let m = MetaBuf::new(Version::V1_8);
        let bytes = m.finish();
        assert_eq!(*bytes.last().unwrap(), 0x7F);
    }

    fn vector3_type(version: Version) -> u8 {
        let mut m = MetaBuf::new(version);
        m.vector3(12, 1.0, 1.0, 1.0);
        m.finish()[1]
    }

    #[test]
    fn vector3_serializer_ids() {
        assert_eq!(vector3_type(Version::V1_19_4), 26);
        assert_eq!(vector3_type(Version::V1_20), 26);
        assert_eq!(vector3_type(Version::V1_20_5), 29);
        assert_eq!(vector3_type(Version::V1_21_2), 29);
        assert_eq!(vector3_type(Version::V1_21_4), 29);
        assert_eq!(vector3_type(Version::V1_21_5), 33);
        assert_eq!(vector3_type(Version::V1_21_7), 33);
        assert_eq!(vector3_type(Version::V1_21_9), 34);
        assert_eq!(vector3_type(Version::V1_21_11), 35);
        assert_eq!(vector3_type(Version::V26_1), 39);
        assert_eq!(vector3_type(Version::V26_2), 39);
    }

    #[test]
    fn float_type_is_3_on_display_versions() {
        let mut m = MetaBuf::new(Version::V1_19_4);
        m.float(18, 0.5);
        let bytes = m.finish();
        assert_eq!(bytes[0], 18);
        assert_eq!(bytes[1], 3);
    }

    #[test]
    fn player_skin_parts_indices_match_protocol_versions() {
        assert_eq!(player_skin_parts_index(Version::V1_7_6), None);
        assert_eq!(player_skin_parts_index(Version::V1_8), Some(10));
        assert_eq!(player_skin_parts_index(Version::V1_9_4), Some(12));
        assert_eq!(player_skin_parts_index(Version::V1_13_2), Some(13));
        assert_eq!(player_skin_parts_index(Version::V1_14_4), Some(15));
        assert_eq!(player_skin_parts_index(Version::V1_16_4), Some(16));
        assert_eq!(player_skin_parts_index(Version::V1_21_7), Some(17));
        assert_eq!(player_skin_parts_index(Version::V1_21_9), Some(16));
        assert_eq!(player_skin_parts_index(Version::V26_3), Some(16));

        let pkt = player_skin_parts(42, Version::V1_21_9).unwrap();
        assert_eq!(pkt.entity_id, 42);
        assert_eq!(pkt.entries, vec![16, 0, SKIN_PARTS_ALL, 0xFF]);
    }
}
