// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::Ordering;

use hollow_protocol::registry::Version;
use hollow_world::known_item_id;

use crate::connection::ClientConnection;
use crate::packets::play::set_player_inventory::PacketSetPlayerInventory;

const PICK_REACH_SQUARED: f64 = 36.0;
const PLAYER_EYE_HEIGHT: f64 = 1.62;

pub(crate) fn handle(conn: &ClientConnection, x: i32, y: i32, z: i32) {
    let cfg = &conn.server.config;
    if !cfg.world.pick_items || cfg.player.game_mode != 1 {
        return;
    }
    let Some(schematic) = conn.server.snapshots.schematic() else {
        return;
    };
    let pose = super::visibility::current_pose(conn);
    let block_x = f64::from(x) + 0.5;
    let block_y = f64::from(y) + 0.5;
    let block_z = f64::from(z) + 0.5;
    let dx = block_x - pose.x;
    let dy = block_y - (pose.y + PLAYER_EYE_HEIGHT);
    let dz = block_z - pose.z;
    if dx * dx + dy * dy + dz * dz > PICK_REACH_SQUARED
        || cfg
            .world
            .border
            .is_some_and(|b| !b.contains(block_x, block_z))
    {
        return;
    }
    let slot = conn.shared.held_hotbar.load(Ordering::Relaxed);
    if cfg.join_items.enable
        && cfg
            .join_items
            .items
            .iter()
            .any(|item| i32::from(item.slot) == slot)
    {
        return;
    }
    if let Some(item_id) = item_for_block(schematic.block_at(x, y, z), conn.version()) {
        if cfg.join_items.enable && cfg.join_items.locked && !cfg.join_items.items.is_empty() {
            conn.shared
                .picked_hotbar
                .lock()
                .unwrap()
                .get_or_insert_with(|| Box::new([0; 9]))[slot as usize] = item_id;
        }
        conn.send_packet(&PacketSetPlayerInventory { slot, item_id });
    }
}

fn item_for_block(block: &str, version: Version) -> Option<i32> {
    let name = block.split_once('[').map_or(block, |(name, _)| name);
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    known_item_id(name, version).filter(|&id| id > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_plain_item_for_a_valid_state_without_fallback() {
        let version = Version::V26_3;
        assert_eq!(
            item_for_block("minecraft:oak_log[axis=z]", version),
            known_item_id("oak_log", version)
        );
        assert!(item_for_block("minecraft:oak_log[axis=z]", version).is_some());
        assert!(item_for_block("minecraft:air", version).is_none());
        assert!(item_for_block("fictional:red_stone", version).is_none());
    }
}
