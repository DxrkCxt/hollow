// SPDX-License-Identifier: GPL-3.0-only

//! Window-id 0 contents (player inventory), used to give join-items.

use hollow_data::JoinItem;
use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use crate::packets::play::slot;
use crate::placeholders::Placeholders;

pub struct PacketPlayerInventory<'a> {
    pub items: &'a [JoinItem],
    pub placeholders: &'a Placeholders,
}

impl PacketOut for PacketPlayerInventory<'_> {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        self.write_contents(buf, version, None);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::WindowItems
    }
}

impl<'a> PacketPlayerInventory<'a> {
    pub(crate) fn with_picked_hotbar(self, picked_hotbar: &'a [i32; 9]) -> impl PacketOut + 'a {
        PlayerInventoryResync {
            inventory: self,
            picked_hotbar,
        }
    }

    fn write_contents(
        &self,
        buf: &mut ByteMessage,
        version: Version,
        picked_hotbar: Option<&[i32; 9]>,
    ) {
        let size: i16 = if version.more_or_equal(Version::V1_9) {
            46
        } else {
            45
        };
        if version.more_or_equal(Version::V1_21_2) {
            buf.write_var_int(0);
        } else {
            buf.write_u8(0);
        }
        if version.more_or_equal(Version::V1_17_1) {
            buf.write_var_int(1);
        }
        if version.more_or_equal(Version::V1_17_1) {
            buf.write_var_int(size as i32);
        } else {
            buf.write_i16(size);
        }
        for proto in 0..size {
            if let Some(item) = self.items.iter().find(|i| i.protocol_slot() == proto) {
                slot::write_named_slot(
                    buf,
                    version,
                    &item.material,
                    item.amount,
                    &item.name,
                    &item.lore,
                    self.placeholders,
                );
            } else if let Some(item_id) = picked_hotbar
                .filter(|_| version.more_or_equal(Version::V1_21_4) && (36..45).contains(&proto))
                .map(|picked| picked[(proto - 36) as usize])
                .filter(|&id| id > 0)
            {
                slot::write_plain_slot(buf, item_id);
            } else {
                slot::write_empty_slot(buf, version);
            }
        }
        if version.more_or_equal(Version::V1_17_1) {
            slot::write_empty_slot(buf, version);
        }
    }
}

struct PlayerInventoryResync<'a> {
    inventory: PacketPlayerInventory<'a>,
    picked_hotbar: &'a [i32; 9],
}

impl PacketOut for PlayerInventoryResync<'_> {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        self.inventory
            .write_contents(buf, version, Some(self.picked_hotbar));
    }

    fn kind(&self) -> PacketKind {
        PacketKind::WindowItems
    }
}
