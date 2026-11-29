// SPDX-License-Identifier: GPL-3.0-only

//! Play-state features.
//!
//! Connection code talks to this module (join/leave and inbound play packets),
//! not to individual features. `packets/play` is the wire layer; this module is
//! the behaviour that runs after the client reaches Play.

pub mod actions;
pub mod commands;
pub mod luckperms;
pub mod scoreboard;
pub mod tab_sort;
pub mod world;

use std::sync::atomic::Ordering;

use hollow_protocol::packet::WindowSlotAction;

use crate::connection::ClientConnection;
use crate::server::log;

/// Initialize the player's world before announcing and spawning peers.
pub fn on_enter(conn: &ClientConnection) {
    let name = if log::is_debug() {
        conn.shared.username().unwrap_or_default()
    } else {
        String::new()
    };
    let cfg = &conn.server.config;
    log::trace_join(|| {
        format!(
            "{name} on_enter npcs={} holos={} menus={} boards={} join_items={}",
            cfg.npcs.len(),
            cfg.holograms.len(),
            cfg.menus.len(),
            cfg.scoreboard.boards.len(),
            cfg.join_items.items.len()
        )
    });
    if !cfg.npcs.is_empty() || !cfg.holograms.is_empty() {
        let ph = conn.placeholders();
        world::npc::spawn_all(conn, &ph);
        log::trace_join(|| format!("{name} npcs spawned"));
        world::hologram::spawn_all(conn, &ph);
        log::trace_join(|| format!("{name} holograms spawned"));
    }
    world::join_items::give(conn);
    {
        let _peers = conn.server.peer_lifecycle.lock().unwrap();
        if !conn.shared.is_connected() {
            return;
        }
        world::border::send(conn);
        tab_sort::on_play_join(conn);
        log::trace_join(|| format!("{name} tab_sort"));
        world::visibility::on_play_join(conn);
        log::trace_join(|| format!("{name} visibility"));
        conn.shared.play_ready.store(true, Ordering::Release);
    }
    scoreboard::on_play_join(conn);
    log::trace_join(|| {
        format!(
            "{name} scoreboard enable={} hidden={}",
            cfg.scoreboard.enable,
            cfg.scoreboard.enable && cfg.scoreboard.hidden_by_default
        )
    });
    send_action_bar(conn);
}

fn send_action_bar(conn: &ClientConnection) {
    let p = &conn.server.config.presentation;
    if !p.use_action_bar || p.action_bar_template.is_empty() {
        return;
    }
    let parsed = hollow_text::parse(&conn.placeholders().apply(&p.action_bar_template));
    actions::send_chat(
        conn,
        parsed,
        crate::packets::play::chat_message::PositionLegacy::ActionBar,
    );
}

/// Before the connection is dropped from the play roster.
pub fn on_leave(conn: &ClientConnection) {
    world::visibility::on_quit(conn);
    tab_sort::on_quit(conn);
}

pub fn on_command(conn: &ClientConnection, command: &str) {
    commands::handle(conn, command);
}

pub fn on_chat(conn: &ClientConnection, message: &str) {
    if message.starts_with('/') {
        commands::handle(conn, message);
    }
}

pub fn on_plugin_message(conn: &ClientConnection, channel: &str, data: &[u8]) {
    luckperms::on_plugin_message(conn, channel, data);
}

pub fn on_interact(conn: &ClientConnection, entity_id: i32) {
    world::npc::handle_click(conn, entity_id);
    world::hologram::handle_click(conn, entity_id);
}

pub fn on_click_window(conn: &ClientConnection, window_id: i32, slot: i16) {
    let menu_size = world::menu::handle_click(conn, window_id, slot);
    world::join_items::handle_inv_click(conn, window_id, slot, menu_size);
}

pub(crate) fn on_change_window_slots(
    conn: &ClientConnection,
    window_id: i32,
    slot: i16,
    action: WindowSlotAction,
) {
    let menu_size = world::menu::handle_click(conn, window_id, slot);
    world::join_items::handle_inv_action(conn, window_id, slot, menu_size, Some(action));
}

pub fn on_close_window(conn: &ClientConnection, window_id: i32) {
    world::menu::handle_close(conn, window_id);
}

pub fn on_move(
    conn: &ClientConnection,
    x: f64,
    y: f64,
    z: f64,
    yaw: Option<f32>,
    pitch: Option<f32>,
) {
    if !x.is_finite()
        || !y.is_finite()
        || !z.is_finite()
        || yaw.is_some_and(|angle| !angle.is_finite())
        || pitch.is_some_and(|angle| !angle.is_finite())
    {
        return;
    }
    if world::on_void(conn, y) || world::border::on_move(conn, x, z) {
        return;
    }
    world::visibility::on_move(conn, x, y, z, yaw, pitch);
}

pub fn on_look(conn: &ClientConnection, yaw: f32, pitch: f32) {
    if yaw.is_finite() && pitch.is_finite() {
        world::visibility::on_look(conn, yaw, pitch);
    }
}

pub fn on_use_item(conn: &ClientConnection) {
    world::join_items::handle_use(conn);
}

pub fn on_held_item(conn: &ClientConnection, slot: i32) {
    world::join_items::handle_held(conn, slot);
}

pub fn on_dig(conn: &ClientConnection, status: i32) {
    // 3 = drop stack, 4 = drop item, 6 = swap item with offhand (F key, 1.9+).
    if status == 3 || status == 4 || status == 6 {
        world::join_items::handle_drop(conn);
        if status == 6 && conn.server.config.join_items.locked {
            world::join_items::give(conn);
        }
    }
}

pub fn on_player_abilities(conn: &ClientConnection, flying: bool) {
    let allowed = conn
        .shared
        .can_fly
        .load(std::sync::atomic::Ordering::Relaxed)
        || conn.server.config.player.game_mode == 3;
    conn.shared
        .flying
        .store(flying && allowed, std::sync::atomic::Ordering::Relaxed);
}
