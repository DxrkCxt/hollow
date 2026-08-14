// SPDX-License-Identifier: GPL-3.0-only

//! World holograms: `text_display` / `item_display` (1.19.4+) and armor stands.
//! Field indices follow https://kennytv.eu/entity-data/ and the 26.2 wiki layout.

use hollow_data::{Hologram, HologramKind};
use hollow_protocol::registry::Version;
use hollow_protocol::uuid_util;

use crate::connection::ClientConnection;
use crate::interact::items;
use crate::packets::play::entity_metadata::{
    FLAG_INVISIBLE, MetaBuf, PacketEntityMetadata, armor_stand_flag_index,
};
use crate::packets::play::spawn_entity::PacketSpawnEntity;
use crate::packets::play::spawn_living::PacketSpawnLiving;
use crate::placeholders::Placeholders;

const LINE_GAP: f64 = 0.28;

pub fn spawn_all(conn: &ClientConnection, ph: &Placeholders) {
    for holo in &conn.server.config.holograms {
        spawn_one(conn, holo, ph);
    }
}

pub fn handle_click(conn: &ClientConnection, entity_id: i32, ph: &Placeholders) {
    let modern = conn.version().more_or_equal(Version::V1_19_4);
    for holo in &conn.server.config.holograms {
        if holo.on_click.is_none() {
            continue;
        }
        let resolved = holo.resolve(modern);
        let span = resolved.entity_span();
        if entity_id >= holo.entity_id && entity_id < holo.entity_id + span {
            crate::actions::execute(conn, &holo.on_click, ph);
            return;
        }
    }
}

fn spawn_one(conn: &ClientConnection, holo: &Hologram, ph: &Placeholders) {
    let version = conn.version();
    let holo = holo.resolve(version.more_or_equal(Version::V1_19_4));
    match holo.kind {
        HologramKind::ItemDisplay if version.more_or_equal(Version::V1_19_4) => {
            spawn_item_display(conn, &holo, ph);
        }
        HologramKind::TextDisplay | HologramKind::Auto
            if version.more_or_equal(Version::V1_19_4) =>
        {
            spawn_text_display(conn, &holo, ph);
        }
        _ => spawn_stands(conn, &holo, ph),
    }
}

fn spawn_text_display(conn: &ClientConnection, holo: &Hologram, ph: &Placeholders) {
    let version = conn.version();
    let text = holo
        .line_texts()
        .iter()
        .map(|l| ph.apply(l))
        .collect::<Vec<_>>()
        .join("\n");
    let eid = holo.entity_id;
    spawn_entity(conn, eid, text_display_type(version), holo, holo.y);
    let mut meta = MetaBuf::new(version);
    // Display.billboard = index 15, Byte, CENTER
    meta.byte(15, holo.billboard.protocol());
    // TextDisplay.text = 23, Text Component
    meta.text_component(23, &text);
    meta.varint(24, holo.line_width.max(1));
    meta.varint(25, holo.background);
    meta.byte(26, 0xFF); // fully opaque
    let mut flags = 0u8;
    if holo.shadow {
        flags |= 0x01;
    }
    if holo.see_through {
        flags |= 0x02;
    }
    flags |= 0x04; // default background unless a custom color is the point
    if holo.background != 0x4000_0000 {
        flags &= !0x04;
    }
    meta.byte(27, flags);
    send_meta(conn, eid, meta);
}

fn spawn_item_display(conn: &ClientConnection, holo: &Hologram, ph: &Placeholders) {
    let version = conn.version();
    let eid = holo.entity_id;
    spawn_entity(conn, eid, item_display_type(version), holo, holo.y);
    let mut meta = MetaBuf::new(version);
    meta.byte(15, holo.billboard.protocol());
    meta.slot_header(23);
    let material = if holo.item.is_empty() {
        "nether_star"
    } else {
        &holo.item
    };
    items::write_named_slot(
        meta.inner_mut(),
        version,
        material,
        1,
        &ph.apply(holo.line_texts().first().copied().unwrap_or("")),
        &[],
        ph,
    );
    meta.byte(24, 8); // FIXED
    send_meta(conn, eid, meta);
}

fn spawn_stands(conn: &ClientConnection, holo: &Hologram, ph: &Placeholders) {
    let version = conn.version();
    let lines = holo.line_texts();
    let n = lines.len().max(1);
    for (i, line) in lines.iter().enumerate() {
        let eid = holo.entity_id + i as i32;
        let y = holo.y + (n - 1 - i) as f64 * LINE_GAP;
        let applied = ph.apply(line);
        if version.more_or_equal(Version::V1_19) {
            let uuid = uuid_util::offline_mode_uuid(&format!("holo{eid}"));
            spawn_entity_typed(conn, eid, uuid, armor_stand_type(version), holo, y);
            send_meta(conn, eid, stand_meta(version, holo, &applied));
        } else if version.less(Version::V1_15) {
            conn.send_packet(&PacketSpawnLiving {
                entity_id: eid,
                uuid: uuid_util::offline_mode_uuid(&format!("holo{eid}")),
                entity_type: armor_stand_type(version),
                x: holo.x,
                y,
                z: holo.z,
                yaw: holo.yaw,
                pitch: holo.pitch,
                metadata: stand_meta(version, holo, &applied).finish(),
            });
        } else {
            conn.send_packet(&PacketSpawnLiving {
                entity_id: eid,
                uuid: uuid_util::offline_mode_uuid(&format!("holo{eid}")),
                entity_type: armor_stand_type(version),
                x: holo.x,
                y,
                z: holo.z,
                yaw: holo.yaw,
                pitch: holo.pitch,
                metadata: Vec::new(),
            });
            send_meta(conn, eid, stand_meta(version, holo, &applied));
        }
    }
}

fn stand_meta(version: Version, holo: &Hologram, line: &str) -> MetaBuf {
    let mut meta = MetaBuf::new(version);
    meta.byte(0, FLAG_INVISIBLE);
    meta.custom_name(2, line);
    meta.bool(3, true);
    if version.more_or_equal(Version::V1_10) {
        meta.bool(5, true);
    }
    let mut bits = 0x08;
    if holo.small {
        bits |= 0x01;
    }
    if holo.marker {
        bits |= 0x10;
    }
    meta.byte(armor_stand_flag_index(version), bits);
    meta
}

fn spawn_entity(
    conn: &ClientConnection,
    entity_id: i32,
    entity_type: i32,
    holo: &Hologram,
    y: f64,
) {
    let uuid = uuid_util::offline_mode_uuid(&format!("holo{entity_id}"));
    spawn_entity_typed(conn, entity_id, uuid, entity_type, holo, y);
}

fn spawn_entity_typed(
    conn: &ClientConnection,
    entity_id: i32,
    uuid: uuid::Uuid,
    entity_type: i32,
    holo: &Hologram,
    y: f64,
) {
    conn.send_packet(&PacketSpawnEntity {
        entity_id,
        uuid,
        entity_type,
        x: holo.x,
        y,
        z: holo.z,
        yaw: holo.yaw,
        pitch: holo.pitch,
        head_yaw: holo.yaw,
    });
}

fn send_meta(conn: &ClientConnection, entity_id: i32, meta: MetaBuf) {
    conn.send_packet(&PacketEntityMetadata {
        entity_id,
        entries: meta.finish(),
    });
}

fn armor_stand_type(version: Version) -> i32 {
    if version.less(Version::V1_13) {
        30
    } else if version.less(Version::V1_19_4) {
        1
    } else if version.less(Version::V1_20_5) {
        2
    } else if version.less(Version::V1_21_2) {
        3
    } else {
        5
    }
}

fn text_display_type(version: Version) -> i32 {
    if version.more_or_equal(Version::V26_2) {
        132
    } else if version.more_or_equal(Version::V1_21_11) {
        131
    } else if version.more_or_equal(Version::V1_21_5) {
        125
    } else if version.more_or_equal(Version::V1_21_2) {
        124
    } else if version.more_or_equal(Version::V1_20_5) {
        105
    } else {
        100
    }
}

fn item_display_type(version: Version) -> i32 {
    if version.more_or_equal(Version::V1_21_11) {
        72
    } else if version.more_or_equal(Version::V1_21_2) {
        69
    } else if version.more_or_equal(Version::V1_20_5) {
        59
    } else {
        55
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hollow_protocol::registry::Version;

    #[test]
    fn display_types_26_2() {
        assert_eq!(text_display_type(Version::V26_2), 132);
        assert_eq!(item_display_type(Version::V26_2), 72);
        assert_eq!(armor_stand_type(Version::V26_2), 5);
    }

    #[test]
    fn stands_use_legacy_type_before_flattening() {
        assert_eq!(armor_stand_type(Version::V1_8), 30);
        assert_eq!(armor_stand_type(Version::V1_16_4), 1);
    }
}
