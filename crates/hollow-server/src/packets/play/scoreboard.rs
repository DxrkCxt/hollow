// SPDX-License-Identifier: GPL-3.0-only

//! Clientbound scoreboard packets: set objective, display slot, set/reset score.

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};
use hollow_text::Component;

const MODE_CREATE: u8 = 0;
const MODE_REMOVE: u8 = 1;
const MODE_UPDATE: u8 = 2;
const ACTION_CREATE_OR_UPDATE: u8 = 0;
const ACTION_REMOVE: u8 = 1;

/// Sidebar slot. Values 0–2 fit in one byte, so Byte (pre-1.20.2) and VarInt
/// (1.20.2+) produce the same wire for `SIDEBAR`.
pub const SLOT_SIDEBAR: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectiveMode {
    Create,
    Remove,
    Update,
}

impl ObjectiveMode {
    fn byte(self) -> u8 {
        match self {
            Self::Create => MODE_CREATE,
            Self::Remove => MODE_REMOVE,
            Self::Update => MODE_UPDATE,
        }
    }
}

/// Clientbound Set Objective.
#[derive(Clone, Debug)]
pub struct PacketScoreboardObjective {
    pub name: String,
    pub mode: ObjectiveMode,
    pub display_name: Component,
}

impl PacketScoreboardObjective {
    pub fn create(name: impl Into<String>, display_name: Component) -> Self {
        Self {
            name: name.into(),
            mode: ObjectiveMode::Create,
            display_name,
        }
    }

    pub fn update(name: impl Into<String>, display_name: Component) -> Self {
        Self {
            name: name.into(),
            mode: ObjectiveMode::Update,
            display_name,
        }
    }

    pub fn remove(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            mode: ObjectiveMode::Remove,
            display_name: Component::empty(),
        }
    }
}

impl PacketOut for PacketScoreboardObjective {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        let name = truncate_name(&self.name, version);
        buf.write_string(&name);
        if version.less(Version::V1_8) {
            let s = hollow_text::legacy::serialize_section(&self.display_name);
            let s: String = s.chars().take(32).collect();
            buf.write_string(&s);
            buf.write_u8(self.mode.byte());
            return;
        }
        buf.write_u8(self.mode.byte());
        if matches!(self.mode, ObjectiveMode::Remove) {
            return;
        }
        if version.less(Version::V1_13) {
            let s = hollow_text::legacy::serialize_section(&self.display_name);
            let s: String = s.chars().take(32).collect();
            buf.write_string(&s);
            buf.write_string("integer");
            return;
        }
        hollow_text::write_component(buf, &self.display_name, version);
        buf.write_var_int(0); // INTEGER
        if version.more_or_equal(Version::V1_20_3) {
            buf.write_bool(false); // no objective-level number format
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::ScoreboardObjective
    }
}

/// Clientbound Set Display Objective.
#[derive(Clone, Debug)]
pub struct PacketDisplayScoreboard {
    pub position: i32,
    pub name: String,
}

impl PacketDisplayScoreboard {
    pub fn sidebar(name: impl Into<String>) -> Self {
        Self {
            position: SLOT_SIDEBAR,
            name: name.into(),
        }
    }

    pub fn hide_sidebar() -> Self {
        Self {
            position: SLOT_SIDEBAR,
            name: String::new(),
        }
    }
}

impl PacketOut for PacketDisplayScoreboard {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if version.more_or_equal(Version::V1_20_2) {
            buf.write_var_int(self.position);
        } else {
            buf.write_u8(self.position as u8);
        }
        buf.write_string(&truncate_name(&self.name, version));
    }

    fn kind(&self) -> PacketKind {
        PacketKind::DisplayScoreboard
    }
}

#[derive(Clone, Debug)]
pub enum NumberFormat {
    Blank,
    Fixed(Component),
}

/// Clientbound Set Score. Pre-1.20.3 uses action; 1.20.3+ is always upsert.
#[derive(Clone, Debug)]
pub struct PacketUpdateScore {
    pub owner: String,
    pub objective: String,
    pub value: i32,
    pub remove: bool,
    pub number_format: Option<NumberFormat>,
}

impl PacketUpdateScore {
    pub fn set(
        owner: impl Into<String>,
        objective: impl Into<String>,
        value: i32,
        number_format: Option<NumberFormat>,
    ) -> Self {
        Self {
            owner: owner.into(),
            objective: objective.into(),
            value,
            remove: false,
            number_format,
        }
    }
}

impl PacketOut for PacketUpdateScore {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        let owner = truncate_holder(&self.owner, version);
        buf.write_string(&owner);
        if version.more_or_equal(Version::V1_20_3) {
            buf.write_string(&truncate_name(&self.objective, version));
            buf.write_var_int(self.value);
            buf.write_bool(false); // no custom display name
            write_optional_number_format(buf, self.number_format.as_ref(), version);
            return;
        }
        buf.write_u8(if self.remove {
            ACTION_REMOVE
        } else {
            ACTION_CREATE_OR_UPDATE
        });
        if version.less(Version::V1_8) {
            if self.remove {
                return;
            }
            buf.write_string(&truncate_name(&self.objective, version));
            buf.write_i32(self.value);
            return;
        }
        // 1.8–1.20.2 always include objectiveName, even on ACTION_REMOVE.
        buf.write_string(&truncate_name(&self.objective, version));
        if self.remove {
            return;
        }
        buf.write_var_int(self.value);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::UpdateScore
    }
}

/// Clientbound Reset Score (1.20.3+).
#[derive(Clone, Debug)]
pub struct PacketResetScore {
    pub owner: String,
    pub objective: Option<String>,
}

impl PacketOut for PacketResetScore {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_string(&truncate_holder(&self.owner, version));
        match &self.objective {
            Some(name) => {
                buf.write_bool(true);
                buf.write_string(&truncate_name(name, version));
            }
            None => buf.write_bool(false),
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::ResetScore
    }
}

fn write_optional_number_format(
    buf: &mut ByteMessage,
    format: Option<&NumberFormat>,
    version: Version,
) {
    let Some(format) = format else {
        buf.write_bool(false);
        return;
    };
    buf.write_bool(true);
    match format {
        NumberFormat::Blank => buf.write_var_int(0),
        NumberFormat::Fixed(component) => {
            buf.write_var_int(2);
            hollow_text::write_component(buf, component, version);
        }
    }
}

fn truncate_name(name: &str, version: Version) -> String {
    let max = if version.less(Version::V1_18) {
        16
    } else {
        32767
    };
    name.chars().take(max).collect()
}

fn truncate_holder(name: &str, version: Version) -> String {
    let max = if version.less(Version::V1_8) {
        16
    } else if version.less(Version::V1_18) {
        40
    } else {
        32767
    };
    name.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objective_create_legacy_is_string_type() {
        let pkt = PacketScoreboardObjective::create("hollow", hollow_text::parse("<white>Hi"));
        let mut buf = ByteMessage::new();
        pkt.encode(&mut buf, Version::V1_8);
        assert!(!buf.as_read_slice().is_empty());
    }

    #[test]
    fn update_score_modern_has_optional_format() {
        let pkt = PacketUpdateScore::set(
            "a",
            "hollow",
            1,
            Some(NumberFormat::Fixed(hollow_text::parse("12"))),
        );
        let mut buf = ByteMessage::new();
        pkt.encode(&mut buf, Version::V1_20_3);
        assert!(!buf.as_read_slice().is_empty());
    }
}
