// SPDX-License-Identifier: GPL-3.0-only

//! World holograms: `text_display` / `item_display` (1.19.4+) and armor stands.
//! Field indices follow https://kennytv.eu/entity-data/ and the 26.2 wiki layout.

use hollow_data::{Hologram, HologramKind};
use hollow_protocol::registry::Version;
use hollow_protocol::uuid_util;

use crate::connection::ClientConnection;
use crate::packets::play::entity_metadata::{
    FLAG_GLOWING, FLAG_INVISIBLE, MetaBuf, PacketEntityMetadata, armor_stand_flag_index,
};
use crate::packets::play::slot;
use crate::packets::play::spawn_entity::PacketSpawnEntity;
use crate::packets::play::spawn_living::PacketSpawnLiving;
use crate::placeholders::Placeholders;

const LINE_GAP: f64 = 0.28;

pub fn spawn_all(conn: &ClientConnection, ph: &Placeholders) {
    for holo in &conn.server.config.holograms {
        spawn_one(conn, holo, ph);
    }
}

pub fn handle_click(conn: &ClientConnection, entity_id: i32) {
    let modern = conn.version().more_or_equal(Version::V1_19_4);
    for holo in &conn.server.config.holograms {
        if holo.on_click.is_none() {
            continue;
        }
        let overlay = if modern { &holo.modern } else { &holo.legacy };
        let kind = overlay
            .as_ref()
            .and_then(|overlay| overlay.kind)
            .filter(|kind| !kind.is_auto())
            .unwrap_or(holo.kind);
        let span = if modern && kind != HologramKind::ArmorStand {
            1
        } else {
            overlay
                .as_ref()
                .and_then(|overlay| overlay.lines.as_ref())
                .unwrap_or(&holo.lines)
                .len()
                .max(1)
        };
        if entity_id
            .checked_sub(holo.entity_id)
            .is_some_and(|offset| offset >= 0 && (offset as usize) < span)
        {
            crate::play::actions::execute(conn, &holo.on_click, &conn.placeholders());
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
    write_display_common(&mut meta, holo);
    // TextDisplay: 23–27 on 1.20.2+ (kennytv / wiki 26.2); one lower on 1.19.4–1.20.1.
    let text_i = display_index(version, 12);
    meta.text_component(text_i, &text);
    meta.varint(text_i + 1, holo.line_width.max(1));
    meta.varint(text_i + 2, holo.background);
    meta.byte(text_i + 3, holo.display.opacity);
    meta.byte(text_i + 4, holo.text_style_flags());
    send_meta(conn, eid, meta);
}

fn spawn_item_display(conn: &ClientConnection, holo: &Hologram, ph: &Placeholders) {
    let version = conn.version();
    let eid = holo.entity_id;
    spawn_entity(conn, eid, item_display_type(version), holo, holo.y);
    let mut meta = MetaBuf::new(version);
    write_display_common(&mut meta, holo);
    let item_i = display_index(version, 12);
    meta.slot_header(item_i);
    let material = if holo.item.is_empty() {
        "nether_star"
    } else {
        &holo.item
    };
    slot::write_named_slot(
        meta.inner_mut(),
        version,
        material,
        1,
        holo.line_texts().first().copied().unwrap_or(""),
        &[],
        ph,
    );
    meta.byte(item_i + 1, holo.display.item_transform.protocol());
    send_meta(conn, eid, meta);
}

fn nearly(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-5
}

/// Display field 0 = translation. 1.20.2 inserted pos/rot interpolation at index 10,
/// so every Display/Text/Item field after that is +1 versus 1.19.4–1.20.1.
fn display_index(version: Version, offset_from_translation: u8) -> u8 {
    let translation = if version.more_or_equal(Version::V1_20_2) {
        11
    } else {
        10
    };
    translation + offset_from_translation
}

fn write_display_common(meta: &mut MetaBuf, holo: &Hologram) {
    let d = &holo.display;
    let v = meta.version();
    if !d.translation.is_zero() {
        meta.vector3(
            display_index(v, 0),
            d.translation.x,
            d.translation.y,
            d.translation.z,
        );
    }
    if !d.scale.is_one() {
        meta.vector3(display_index(v, 1), d.scale.x, d.scale.y, d.scale.z);
    }
    if !d.left_rotation.is_identity() {
        meta.quaternion(
            display_index(v, 2),
            d.left_rotation.x,
            d.left_rotation.y,
            d.left_rotation.z,
            d.left_rotation.w,
        );
    }
    if !d.right_rotation.is_identity() {
        meta.quaternion(
            display_index(v, 3),
            d.right_rotation.x,
            d.right_rotation.y,
            d.right_rotation.z,
            d.right_rotation.w,
        );
    }
    meta.byte(display_index(v, 4), holo.billboard.protocol());
    if d.brightness != -1 {
        meta.varint(display_index(v, 5), d.brightness);
    }
    if !nearly(d.view_range, 1.0) {
        meta.float(display_index(v, 6), d.view_range);
    }
    if !nearly(d.shadow_radius, 0.0) {
        meta.float(display_index(v, 7), d.shadow_radius);
    }
    if !nearly(d.shadow_strength, 1.0) {
        meta.float(display_index(v, 8), d.shadow_strength);
    }
    if !nearly(d.width, 0.0) {
        meta.float(display_index(v, 9), d.width);
    }
    if !nearly(d.height, 0.0) {
        meta.float(display_index(v, 10), d.height);
    }
    if d.glow_color != -1 {
        meta.byte(0, FLAG_GLOWING);
        meta.varint(display_index(v, 11), d.glow_color);
    }
}

fn spawn_stands(conn: &ClientConnection, holo: &Hologram, ph: &Placeholders) {
    let version = conn.version();
    // Armor stands did not exist in Minecraft 1.7.
    if version.less(Version::V1_8) {
        return;
    }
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
    if version.more_or_equal(Version::V26_3) {
        135
    } else if version.more_or_equal(Version::V26_2) {
        132
    } else if version.more_or_equal(Version::V1_21_11) {
        131
    } else if version.more_or_equal(Version::V1_21_9) {
        128
    } else if version.more_or_equal(Version::V1_21_6) {
        126
    } else if version.more_or_equal(Version::V1_21_5) {
        125
    } else if version.more_or_equal(Version::V1_21_2) {
        124
    } else if version.more_or_equal(Version::V1_20_5) {
        105
    } else if version.more_or_equal(Version::V1_20_3) {
        101
    } else {
        100
    }
}

fn item_display_type(version: Version) -> i32 {
    if version.more_or_equal(Version::V26_3) {
        73
    } else if version.more_or_equal(Version::V1_21_11) {
        72
    } else if version.more_or_equal(Version::V1_21_9) {
        71
    } else if version.more_or_equal(Version::V1_21_6) {
        70
    } else if version.more_or_equal(Version::V1_21_2) {
        69
    } else if version.more_or_equal(Version::V1_20_5) {
        59
    } else if version.more_or_equal(Version::V1_20_3) {
        56
    } else {
        55
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packets::play::spawn_entity::player_entity_type;
    use hollow_protocol::registry::Version;

    #[test]
    fn display_types_26_2() {
        assert_eq!(text_display_type(Version::V26_2), 132);
        assert_eq!(item_display_type(Version::V26_2), 72);
        assert_eq!(armor_stand_type(Version::V26_2), 5);
        assert_eq!(player_entity_type(Version::V26_2), 156);
        assert_eq!(player_entity_type(Version::V1_21_11), 155);
    }

    #[test]
    fn display_types_26_3() {
        assert_eq!(text_display_type(Version::V26_3), 135);
        assert_eq!(item_display_type(Version::V26_3), 73);
        assert_eq!(armor_stand_type(Version::V26_3), 5);
        assert_eq!(player_entity_type(Version::V26_3), 159);
    }

    #[test]
    fn display_field_indices_match_kennytv() {
        // 1.20.2+ / 26.2: translation 11, text 23
        assert_eq!(display_index(Version::V1_20_2, 0), 11);
        assert_eq!(display_index(Version::V26_2, 12), 23);
        // 1.19.4–1.20.1: no pos/rot interpolation field
        assert_eq!(display_index(Version::V1_19_4, 0), 10);
        assert_eq!(display_index(Version::V1_20, 12), 22);
    }

    #[test]
    fn stands_use_legacy_type_before_flattening() {
        assert_eq!(armor_stand_type(Version::V1_8), 30);
        assert_eq!(armor_stand_type(Version::V1_16_4), 1);
    }
}
