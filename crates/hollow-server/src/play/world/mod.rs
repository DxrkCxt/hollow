// SPDX-License-Identifier: GPL-3.0-only

//! Things the player sees and clicks in the limbo world.

pub(crate) mod border;
pub mod hologram;
pub mod join_items;
pub mod menu;
pub mod npc;
pub(crate) mod pick_item;
pub mod visibility;

use crate::connection::ClientConnection;

/// Teleport back to spawn when the player falls below `world.minY`.
pub fn on_void(conn: &ClientConnection, y: f64) -> bool {
    let w = &conn.server.config.world;
    if !(w.void_teleport && y < w.min_y) {
        return false;
    }
    conn.teleport_to_spawn();
    let raw = hollow_text::minimessage::serialize(&w.void_message);
    if raw.is_empty() {
        return true;
    }
    let msg = hollow_text::parse(&conn.placeholders().apply(&raw));
    crate::play::actions::send_chat(
        conn,
        msg,
        crate::packets::play::chat_message::PositionLegacy::Chat,
    );
    true
}
