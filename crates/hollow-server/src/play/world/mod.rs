// SPDX-License-Identifier: GPL-3.0-only

//! Things the player sees and clicks in the limbo world.

pub(crate) mod border;
pub mod hologram;
pub mod join_items;
pub mod menu;
pub mod npc;
pub(crate) mod pick_item;
pub mod visibility;

use std::sync::atomic::Ordering;

use crate::connection::ClientConnection;

const VOID_TELEPORT_DEBOUNCE_MS: i64 = 500;

/// Teleport back to spawn when the player falls below `world.minY`.
pub fn on_void(conn: &ClientConnection, y: f64) -> bool {
    let w = &conn.server.config.world;
    if !(w.void_teleport && y < w.min_y) {
        return false;
    }
    let now = crate::time::monotonic_ms();
    let prev = conn.shared.last_void_tp_ms.load(Ordering::Relaxed);
    if prev != 0 && now - prev < VOID_TELEPORT_DEBOUNCE_MS {
        return true;
    }
    conn.shared.last_void_tp_ms.store(now, Ordering::Relaxed);
    conn.teleport_to_spawn();
    if w.void_message_template.is_empty() {
        return true;
    }
    let msg = hollow_text::parse(&conn.placeholders().apply(&w.void_message_template));
    crate::play::actions::send_chat(
        conn,
        msg,
        crate::packets::play::chat_message::PositionLegacy::Chat,
    );
    true
}
