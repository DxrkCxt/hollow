// SPDX-License-Identifier: GPL-3.0-only

//! ItemJoin-style join items: hotbar / inventory items that run actions on use.

use std::sync::atomic::Ordering;

use hollow_data::{JoinItem, protocol_to_bukkit};

use crate::connection::ClientConnection;
use crate::packets::play::player_inventory::PacketPlayerInventory;
use crate::placeholders::Placeholders;
use crate::play::actions;

pub fn give(conn: &ClientConnection) {
    let cfg = &conn.server.config.join_items;
    if !cfg.enable || cfg.items.is_empty() {
        return;
    }
    let ph = conn.placeholders();
    conn.send_packet(&PacketPlayerInventory {
        items: &cfg.items,
        placeholders: &ph,
    });
}

pub fn handle_use(conn: &ClientConnection) {
    let cfg = &conn.server.config.join_items;
    if !cfg.enable {
        return;
    }
    let held = conn.shared.held_hotbar.load(Ordering::Relaxed) as i16;
    if let Some(item) = find_slot(cfg.items.iter(), held) {
        run(conn, item);
    }
    if cfg.locked {
        give(conn);
    }
}

pub fn handle_drop(conn: &ClientConnection) {
    let cfg = &conn.server.config.join_items;
    if !cfg.enable {
        return;
    }
    let held = conn.shared.held_hotbar.load(Ordering::Relaxed) as i16;
    if let Some(item) = find_slot(cfg.items.iter(), held) {
        run(conn, item);
    }
    give(conn);
}

pub fn handle_held(conn: &ClientConnection, slot: i32) {
    conn.shared
        .held_hotbar
        .store(slot.clamp(0, 8), Ordering::Relaxed);
}

pub fn handle_inv_click(conn: &ClientConnection, window_id: i32, slot: i16, menu_size: i32) {
    let cfg = &conn.server.config.join_items;
    if !cfg.enable {
        return;
    }
    let bukkit = match window_id {
        0 => protocol_to_bukkit(slot),
        1 if menu_size > 0 => {
            // Player inventory under an open chest: hotbar starts at size+27.
            let hotbar0 = menu_size as i16 + 27;
            if (hotbar0..hotbar0 + 9).contains(&slot) {
                slot - hotbar0
            } else if (menu_size as i16..hotbar0).contains(&slot) {
                9 + (slot - menu_size as i16)
            } else {
                return;
            }
        }
        _ => return,
    };
    if let Some(item) = find_slot(cfg.items.iter(), bukkit) {
        run(conn, item);
    }
    if cfg.locked {
        give(conn);
    }
}

fn find_slot<'a>(
    items: impl IntoIterator<Item = &'a JoinItem>,
    bukkit: i16,
) -> Option<&'a JoinItem> {
    items.into_iter().find(|i| i.slot == bukkit)
}

fn run(conn: &ClientConnection, item: &JoinItem) {
    let ph: Placeholders = conn.placeholders();
    actions::execute(conn, &item.on_click, &ph);
}

#[cfg(test)]
mod tests {
    use hollow_data::{bukkit_to_protocol, protocol_to_bukkit};

    #[test]
    fn hotbar_maps_to_protocol() {
        assert_eq!(bukkit_to_protocol(0), 36);
        assert_eq!(bukkit_to_protocol(8), 44);
        assert_eq!(bukkit_to_protocol(40), 45);
        assert_eq!(protocol_to_bukkit(36), 0);
        assert_eq!(protocol_to_bukkit(45), 40);
    }
}
