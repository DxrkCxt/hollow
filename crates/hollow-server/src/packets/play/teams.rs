// SPDX-License-Identifier: GPL-3.0-only

//! Clientbound Update Teams (Set Player Team). Used for TAB-style tab-list sort.

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};
use hollow_text::Component;

const MODE_CREATE: u8 = 0;
const MODE_REMOVE: u8 = 1;
/// Reset / default team color (1.13+ ChatFormatting.RESET).
const COLOR_RESET: i32 = 21;
const COLOR_WHITE: u8 = 15;

#[derive(Clone, Debug)]
pub struct PacketTeams {
    pub name: String,
    pub mode: TeamMode,
}

#[derive(Clone, Debug)]
pub enum TeamMode {
    Create {
        members: Vec<String>,
        prefix: Component,
        suffix: Component,
    },
    Update {
        prefix: Component,
        suffix: Component,
    },
    Remove,
}

impl PacketTeams {
    pub fn create(name: impl Into<String>, member: &str) -> Self {
        Self::create_styled(name, member, Component::empty(), Component::empty())
    }

    pub fn create_styled(
        name: impl Into<String>,
        member: &str,
        prefix: Component,
        suffix: Component,
    ) -> Self {
        Self {
            name: name.into(),
            mode: TeamMode::Create {
                members: vec![member.to_string()],
                prefix,
                suffix,
            },
        }
    }

    pub fn update_styled(name: impl Into<String>, prefix: Component, suffix: Component) -> Self {
        Self {
            name: name.into(),
            mode: TeamMode::Update { prefix, suffix },
        }
    }

    pub fn remove(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            mode: TeamMode::Remove,
        }
    }
}

impl PacketOut for PacketTeams {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        let name = if version.less(Version::V1_18) {
            self.name.chars().take(16).collect::<String>()
        } else {
            self.name.clone()
        };
        buf.write_string(&name);
        match &self.mode {
            TeamMode::Remove => buf.write_u8(MODE_REMOVE),
            TeamMode::Create {
                members,
                prefix,
                suffix,
            } => {
                buf.write_u8(MODE_CREATE);
                write_team_info(buf, version, prefix, suffix);
                write_members(buf, members, version);
            }
            TeamMode::Update { prefix, suffix } => {
                buf.write_u8(2);
                write_team_info(buf, version, prefix, suffix);
            }
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::Teams
    }
}

fn write_team_info(
    buf: &mut ByteMessage,
    version: Version,
    prefix: &Component,
    suffix: &Component,
) {
    if version.less(Version::V1_13) {
        buf.write_string("");
        write_legacy_affix(buf, prefix, 16);
        write_legacy_affix(buf, suffix, 16);
        buf.write_u8(0);
        if version.more_or_equal(Version::V1_8) {
            buf.write_string("always");
            if version.more_or_equal(Version::V1_9) {
                buf.write_string("always");
            }
            buf.write_u8(COLOR_WHITE);
        }
        return;
    }

    // 1.13+: display name is a component.
    hollow_text::write_component(buf, &Component::empty(), version);

    if version.more_or_equal(Version::V26_2) {
        // 26.2: prefix, suffix, visibility enum, collision enum, optional color, flags.
        hollow_text::write_component(buf, prefix, version);
        hollow_text::write_component(buf, suffix, version);
        buf.write_var_int(0); // ALWAYS
        buf.write_var_int(0); // ALWAYS
        buf.write_bool(false); // no optional team color (RESET is not a color)
        buf.write_u8(0);
        return;
    }

    buf.write_u8(0); // friendly flags
    if version.more_or_equal(Version::V1_21_5) {
        buf.write_var_int(0);
        buf.write_var_int(0);
    } else {
        buf.write_string("always");
        buf.write_string("always");
    }
    if version.more_or_equal(Version::V1_13) {
        buf.write_var_int(COLOR_RESET);
    }
    hollow_text::write_component(buf, prefix, version);
    hollow_text::write_component(buf, suffix, version);
}

fn write_legacy_affix(buf: &mut ByteMessage, component: &Component, max_chars: usize) {
    let s = hollow_text::legacy::serialize_section(component);
    let mut taken: Vec<char> = s.chars().take(max_chars).collect();
    if taken.last() == Some(&'\u{00a7}') {
        taken.pop();
    }
    let s: String = taken.into_iter().collect();
    buf.write_string(&s);
}

fn write_members(buf: &mut ByteMessage, members: &[String], version: Version) {
    if version.less(Version::V1_8) {
        buf.write_i16(members.len() as i16);
    } else {
        buf.write_var_int(members.len() as i32);
    }
    for m in members {
        let s: String = if version.less(Version::V1_8) {
            m.chars().take(16).collect()
        } else if version.less(Version::V1_18) {
            m.chars().take(40).collect()
        } else {
            m.clone()
        };
        buf.write_string(&s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v26_2_info_prefix(team_name: &str, mode: u8) -> Vec<u8> {
        let mut buf = ByteMessage::new();
        buf.write_string(team_name);
        buf.write_u8(mode);
        hollow_text::write_component(&mut buf, &Component::empty(), Version::V26_2);
        hollow_text::write_component(&mut buf, &Component::empty(), Version::V26_2);
        hollow_text::write_component(&mut buf, &Component::empty(), Version::V26_2);
        buf.to_byte_array()
    }

    #[test]
    fn v26_2_create_encodes_absent_color_before_flags_and_members() {
        let packet = PacketTeams::create("team", "Hollow");
        let mut buf = ByteMessage::new();
        packet.encode(&mut buf, Version::V26_2);

        let bytes = buf.to_byte_array();
        let prefix = v26_2_info_prefix("team", MODE_CREATE);
        assert_eq!(&bytes[..prefix.len()], prefix.as_slice());
        assert_eq!(
            &bytes[prefix.len()..],
            &[0, 0, 0, 0, 1, 6, b'H', b'o', b'l', b'l', b'o', b'w'],
            "visibility, collision, absent optional color, flags, then one member",
        );
    }

    #[test]
    fn v26_2_update_encodes_absent_color_before_flags() {
        let packet = PacketTeams::update_styled("team", Component::empty(), Component::empty());
        let mut buf = ByteMessage::new();
        packet.encode(&mut buf, Version::V26_2);

        let bytes = buf.to_byte_array();
        let prefix = v26_2_info_prefix("team", 2);
        assert_eq!(&bytes[..prefix.len()], prefix.as_slice());
        assert_eq!(
            &bytes[prefix.len()..],
            &[0, 0, 0, 0],
            "visibility, collision, absent optional color, then flags",
        );
    }
}
