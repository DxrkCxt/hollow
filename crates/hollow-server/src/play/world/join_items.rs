// SPDX-License-Identifier: GPL-3.0-only

//! ItemJoin-style join items: hotbar / inventory items that run actions on use.

use std::sync::atomic::Ordering;

use hollow_data::{JoinItem, protocol_to_bukkit};
use hollow_protocol::packet::WindowSlotAction;
use hollow_protocol::registry::Version;

use crate::connection::ClientConnection;
use crate::packets::play::player_inventory::PacketPlayerInventory;
use crate::packets::play::set_slot::PacketSetSlot;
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
        if cfg.locked {
            restore_slot(conn, item);
        }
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
        if cfg.locked {
            restore_slot(conn, item);
        }
    } else if cfg.locked {
        forget_picked_item(conn, held);
    }
}

pub fn handle_held(conn: &ClientConnection, slot: i32) {
    conn.shared
        .held_hotbar
        .store(slot.clamp(0, 8), Ordering::Relaxed);
}

pub fn handle_inv_click(conn: &ClientConnection, window_id: i32, slot: i16, menu_size: i32) {
    handle_inv_action(conn, window_id, slot, menu_size, None);
}

pub(crate) fn handle_inv_action(
    conn: &ClientConnection,
    window_id: i32,
    slot: i16,
    menu_size: i32,
    action: Option<WindowSlotAction>,
) {
    let cfg = &conn.server.config.join_items;
    if !cfg.enable {
        return;
    }
    let bukkit = match window_id {
        0 => {
            let last = if conn.version().more_or_equal(Version::V1_9) {
                45
            } else {
                44
            };
            (5..=last).contains(&slot).then(|| protocol_to_bukkit(slot))
        }
        super::menu::WINDOW_ID if menu_size > 0 => {
            // Player inventory under an open chest: hotbar starts at size+27.
            let hotbar0 = menu_size as i16 + 27;
            if (hotbar0..hotbar0 + 9).contains(&slot) {
                Some(slot - hotbar0)
            } else if (menu_size as i16..hotbar0).contains(&slot) {
                Some(9 + (slot - menu_size as i16))
            } else {
                None
            }
        }
        _ => return,
    };
    let clicked = bukkit.and_then(|slot| find_slot(cfg.items.iter(), slot));
    if let Some(item) = clicked {
        run(conn, item);
    }
    if !cfg.locked || cfg.items.is_empty() {
        return;
    }
    if action == Some(WindowSlotAction::Drop) && clicked.is_none() {
        if let Some(slot) = bukkit {
            forget_picked_item(conn, slot);
        }
        return;
    }
    let picked = conn
        .shared
        .picked_hotbar
        .lock()
        .unwrap()
        .as_deref()
        .copied();
    let is_picked = |slot| {
        usize::try_from(slot)
            .ok()
            .and_then(|slot| picked.as_ref()?.get(slot))
            .is_some_and(|&id| id > 0)
    };
    let affects_locked_slots = match action {
        Some(WindowSlotAction::CrossSlot) => true,
        Some(WindowSlotAction::Swap(slot)) => {
            find_slot(cfg.items.iter(), slot).is_some() || is_picked(slot)
        }
        _ => false,
    };
    if clicked.is_some() || bukkit.is_some_and(is_picked) || affects_locked_slots {
        // A client can predict changes to multiple slots when it shift-clicks
        // or swaps with a hotbar key. Restore all items Hollow gave it.
        let ph = conn.placeholders();
        let inventory = PacketPlayerInventory {
            items: &cfg.items,
            placeholders: &ph,
        };
        if let Some(picked) = &picked {
            conn.send_packet(&inventory.with_picked_hotbar(picked));
        } else {
            conn.send_packet(&inventory);
        }
        if conn.version().less(Version::V1_17_1) {
            // Older full-inventory packets lack a carried item field.
            conn.send_packet(&PacketSetSlot {
                window_id: -1,
                slot: -1,
                material: None,
                amount: 0,
                name: "",
                lore: &[],
                placeholders: &ph,
            });
        }
    }
}

fn restore_slot(conn: &ClientConnection, item: &JoinItem) {
    let slot = item.protocol_slot();
    if slot == 45 && conn.version().less(Version::V1_9) {
        return;
    }
    conn.send_packet(&PacketSetSlot {
        window_id: 0,
        slot,
        material: Some(&item.material),
        amount: item.amount,
        name: &item.name,
        lore: &item.lore,
        placeholders: &conn.placeholders(),
    });
}

fn forget_picked_item(conn: &ClientConnection, bukkit: i16) {
    if (0..=8).contains(&bukkit)
        && let Some(picked) = conn.shared.picked_hotbar.lock().unwrap().as_deref_mut()
    {
        picked[bukkit as usize] = 0;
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
