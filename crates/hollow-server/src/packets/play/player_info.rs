// SPDX-License-Identifier: GPL-3.0-only

//! Simplified to ADD_PLAYER action only, as in the Java original.

use std::sync::Arc;

use uuid::Uuid;

use hollow_data::ProfileProperty;
use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

#[derive(Clone, Debug)]
pub struct PacketPlayerInfo {
    pub game_mode: i32,
    pub username: String,
    pub uuid: Uuid,
    pub properties: Vec<ProfileProperty>,
    pub listed: bool,
    /// Optional tab display name (prefix + nick + suffix). 16-char username stays clean.
    pub display_name: Option<Arc<hollow_text::Component>>,
    /// Pre-1.19.3 REMOVE_PLAYER. 1.19.3+ uses [`super::player_info_remove::PacketPlayerInfoRemove`].
    pub remove: bool,
}

impl Default for PacketPlayerInfo {
    fn default() -> Self {
        PacketPlayerInfo {
            game_mode: 3,
            username: String::new(),
            uuid: Uuid::nil(),
            properties: Vec::new(),
            listed: true,
            display_name: None,
            remove: false,
        }
    }
}

fn write_properties(buf: &mut ByteMessage, properties: &[ProfileProperty]) {
    buf.write_var_int(properties.len() as i32);
    for p in properties {
        buf.write_string(&p.name);
        buf.write_string(&p.value);
        match &p.signature {
            Some(sig) => {
                buf.write_bool(true);
                buf.write_string(sig);
            }
            None => buf.write_bool(false),
        }
    }
}

impl PacketOut for PacketPlayerInfo {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if self.remove && version.less(Version::V1_19_3) {
            if version.less(Version::V1_8) {
                buf.write_string(&self.username);
                buf.write_bool(false);
                buf.write_i16(0);
            } else {
                buf.write_var_int(4);
                buf.write_var_int(1);
                buf.write_uuid(self.uuid);
            }
            return;
        }
        if version.less(Version::V1_8) {
            buf.write_string(&self.username);
            buf.write_bool(true);
            buf.write_i16(0);
        } else if version.more_or_equal(Version::V1_19_3) {
            let has_display = self.display_name.is_some();
            buf.write_fixed_bit_set(&[true, false, true, true, false, has_display], 6);

            buf.write_var_int(1);
            buf.write_uuid(self.uuid);
            buf.write_string(&self.username);
            write_properties(buf, &self.properties);
            buf.write_var_int(self.game_mode);
            buf.write_bool(self.listed);
            if let Some(name) = &self.display_name {
                buf.write_bool(true);
                hollow_text::write_component(buf, name, version);
            }
        } else {
            buf.write_var_int(0);
            buf.write_var_int(1);
            buf.write_uuid(self.uuid);
            buf.write_string(&self.username);
            write_properties(buf, &self.properties);
            buf.write_var_int(self.game_mode);
            buf.write_var_int(60);
            if let Some(name) = &self.display_name {
                buf.write_bool(true);
                hollow_text::write_component(buf, name, version);
            } else {
                buf.write_bool(false);
            }

            if version.more_or_equal(Version::V1_19) {
                buf.write_bool(false);
            }
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::PlayerInfo
    }
}
