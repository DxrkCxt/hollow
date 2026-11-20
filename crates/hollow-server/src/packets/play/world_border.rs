// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use crate::configuration::WorldBorderSettings;

pub struct PacketWorldBorder(pub WorldBorderSettings);

impl PacketOut for PacketWorldBorder {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        let border = self.0;
        let legacy = version.less(Version::V1_17);
        if legacy {
            buf.write_var_int(3); // Initialize action in the combined World Border packet.
        }
        buf.write_f64(border.center_x);
        buf.write_f64(border.center_z);
        buf.write_f64(border.diameter);
        buf.write_f64(border.diameter);
        buf.write_var_long(0); // Static border, without interpolation.
        buf.write_var_int(WorldBorderSettings::ABSOLUTE_MAX_SIZE);
        if legacy {
            buf.write_var_int(border.warning_time);
            buf.write_var_int(border.warning_distance);
        } else {
            buf.write_var_int(border.warning_distance);
            buf.write_var_int(border.warning_time);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::WorldBorder
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_initialization_uses_versioned_action_and_warning_order() {
        let packet = PacketWorldBorder(WorldBorderSettings {
            center_x: 5.0,
            center_z: -7.0,
            diameter: 128.0,
            warning_distance: 3,
            warning_time: 12,
        });
        for (version, warning_first, warning_second) in
            [(Version::V1_16_4, 12, 3), (Version::V26_3, 3, 12)]
        {
            let mut buf = ByteMessage::new();
            packet.encode(&mut buf, version);
            if version == Version::V1_16_4 {
                assert_eq!(buf.read_var_int().unwrap(), 3);
            }
            assert_eq!(buf.read_f64().unwrap(), 5.0);
            assert_eq!(buf.read_f64().unwrap(), -7.0);
            assert_eq!(buf.read_f64().unwrap(), 128.0);
            assert_eq!(buf.read_f64().unwrap(), 128.0);
            assert_eq!(buf.read_u8().unwrap(), 0);
            assert_eq!(buf.read_var_int().unwrap(), 29_999_984);
            assert_eq!(buf.read_var_int().unwrap(), warning_first);
            assert_eq!(buf.read_var_int().unwrap(), warning_second);
            assert_eq!(buf.readable_bytes(), 0);
        }
    }
}
