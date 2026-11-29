// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};
use hollow_world::DimensionRegistry;

pub struct PacketUpdateTags<'a> {
    pub registry: &'a DimensionRegistry,
    pub compact: bool,
}

impl PacketOut for PacketUpdateTags<'_> {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        if self.compact {
            self.registry.write_compact_update_tags(version, buf);
        } else {
            self.registry.write_update_tags(version, buf);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::UpdateTags
    }
}
