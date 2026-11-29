// SPDX-License-Identifier: GPL-3.0-only

use hollow_data::{Npc, ProfileProperty};
use hollow_protocol::registry::Version;
use hollow_protocol::uuid_util;

use crate::connection::ClientConnection;
use crate::packets::play::entity_head_look::PacketEntityHeadLook;
use crate::packets::play::entity_metadata::player_skin_parts;
use crate::packets::play::player_info::PacketPlayerInfo;
use crate::packets::play::spawn_entity::{PacketSpawnEntity, player_entity_type};
use crate::packets::play::spawn_player::PacketSpawnPlayer;
use crate::placeholders::Placeholders;
use crate::play::actions;

pub fn spawn_all(conn: &ClientConnection, ph: &Placeholders) {
    for npc in &conn.server.config.npcs {
        spawn_one(conn, npc, ph);
    }
}

fn spawn_one(conn: &ClientConnection, npc: &Npc, ph: &Placeholders) {
    let name = {
        let raw = ph.apply(npc.display_name());
        let plain = hollow_text::plain::serialize(&hollow_text::parse(&raw));
        let mut s: String = plain.chars().take(16).collect();
        if s.is_empty() {
            s = format!("npc{}", npc.entity_id);
        }
        s
    };
    let uuid = uuid_util::offline_mode_uuid(&format!("hollow-npc:{}:{name}", npc.entity_id));
    let properties = skin_properties(npc);
    let version = conn.version();

    conn.send_packet(&PacketPlayerInfo {
        game_mode: 3,
        username: name.clone(),
        uuid,
        properties,
        listed: false,
        display_name: None,
        remove: false,
    });

    if version.more_or_equal(Version::V1_20_2) {
        conn.send_packet(&PacketSpawnEntity {
            entity_id: npc.entity_id,
            uuid,
            entity_type: player_entity_type(version),
            x: npc.x,
            y: npc.y,
            z: npc.z,
            yaw: npc.yaw,
            pitch: npc.pitch,
            head_yaw: npc.yaw,
        });
    } else {
        conn.send_packet(&PacketSpawnPlayer {
            entity_id: npc.entity_id,
            uuid,
            name,
            x: npc.x,
            y: npc.y,
            z: npc.z,
            yaw: npc.yaw,
            pitch: npc.pitch,
        });
    }
    conn.send_packet(&PacketEntityHeadLook {
        entity_id: npc.entity_id,
        yaw: npc.yaw,
    });
    if let Some(skin_meta) = player_skin_parts(npc.entity_id, version) {
        conn.send_packet(&skin_meta);
    }
}

fn skin_properties(npc: &Npc) -> Vec<ProfileProperty> {
    if let (Some(value), sig) = (&npc.skin_value, &npc.skin_signature) {
        return vec![ProfileProperty::new("textures", value.clone(), sig.clone())];
    }
    Vec::new()
}

pub fn handle_click(conn: &ClientConnection, entity_id: i32) {
    let Some(npc) = conn
        .server
        .config
        .npcs
        .iter()
        .find(|n| n.entity_id == entity_id && !n.on_click.is_none())
    else {
        return;
    };
    actions::execute(conn, &npc.on_click, &conn.placeholders());
}

#[cfg(test)]
mod tests {
    use super::skin_properties;
    use hollow_data::{ClickAction, Npc};

    #[test]
    fn textures_property_from_value() {
        let npc = Npc {
            id: "a".into(),
            entity_id: 1001,
            name: "Guide".into(),
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            skin_name: None,
            skin_value: Some("abc".into()),
            skin_signature: Some("sig".into()),
            on_click: ClickAction::None,
        };
        let p = skin_properties(&npc);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].name, "textures");
        assert_eq!(p[0].value, "abc");
    }
}
