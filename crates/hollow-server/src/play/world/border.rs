// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::registry::Version;

use crate::connection::ClientConnection;
use crate::packets::play::world_border::PacketWorldBorder;

pub(crate) fn send(conn: &ClientConnection) {
    if let Some(border) = conn.server.config.world.border
        && conn.version().more_or_equal(Version::V1_8)
    {
        conn.send_packet(&PacketWorldBorder(border));
    }
}

pub(crate) fn on_move(conn: &ClientConnection, x: f64, z: f64) -> bool {
    let Some(border) = conn.server.config.world.border else {
        return false;
    };
    if border.contains(x, z) || conn.version().less(Version::V1_8) {
        return false;
    }
    conn.teleport_to_spawn();
    true
}
