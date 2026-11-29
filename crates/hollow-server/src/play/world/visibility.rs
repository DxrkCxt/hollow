// SPDX-License-Identifier: GPL-3.0-only

//! Other players as entities so they can be seen walking around.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use bytes::Bytes;
use hollow_protocol::registry::Version;

use crate::connection::ClientConnection;
use crate::connection::PlayerPose;
use crate::connection::client_connection::ConnShared;
use crate::packets::play::destroy_entities::PacketDestroyEntities;
use crate::packets::play::entity_head_look::PacketEntityHeadLook;
use crate::packets::play::entity_metadata::player_skin_parts;
use crate::packets::play::player_info::PacketPlayerInfo;
use crate::packets::play::spawn_entity::{PacketSpawnEntity, player_entity_type};
use crate::packets::play::spawn_player::{PacketSpawnPlayer, to_angle};
use crate::packets::play::teleport_entity::PacketTeleportEntity;

const BROADCAST_MIN_INTERVAL: Duration = Duration::from_millis(40);

pub(crate) struct VisiblePose {
    current: PlayerPose,
    sent: PlayerPose,
    last_sent_at: Option<Instant>,
}

impl VisiblePose {
    pub(crate) fn new(pose: PlayerPose) -> Self {
        Self {
            current: pose,
            sent: pose,
            last_sent_at: None,
        }
    }

    fn take_update(&mut self, force: bool) -> Option<(PlayerPose, bool)> {
        let p = self.current;
        let sent = self.sent;
        if (p.x, p.y, p.z, p.yaw, p.pitch) == (sent.x, sent.y, sent.z, sent.yaw, sent.pitch) {
            return None;
        }
        self.take_update_at(Instant::now(), force)
    }

    fn take_update_at(&mut self, now: Instant, force: bool) -> Option<(PlayerPose, bool)> {
        if !force
            && self
                .last_sent_at
                .is_some_and(|last| now.duration_since(last) < BROADCAST_MIN_INTERVAL)
        {
            return None;
        }
        let head_changed = to_angle(self.sent.yaw) != to_angle(self.current.yaw);
        self.sent = self.current;
        self.last_sent_at = Some(now);
        Some((self.current, head_changed))
    }
}

pub fn on_play_join(conn: &ClientConnection) {
    if !conn.server.config.player.see_others {
        return;
    }
    let tab_self = conn.server.config.player.tab_self;
    let game_mode = conn.server.config.player.game_mode;
    for other in conn.server.connections.all_shared_arc().iter() {
        if !is_play_viewer(other, conn.shared.id) {
            continue;
        }
        spawn_remote(&conn.shared, other, tab_self, game_mode);
        spawn_remote(other, &conn.shared, tab_self, game_mode);
    }
}

pub fn on_quit(conn: &ClientConnection) {
    if !conn.server.config.player.see_others {
        return;
    }
    let eid = conn.shared.visible_eid;
    let mut packet = None;
    for other in conn.server.connections.all_shared_arc().iter() {
        if is_play_viewer(other, conn.shared.id) {
            other.send_packet(packet.get_or_insert_with(|| PacketDestroyEntities {
                entity_ids: vec![eid],
            }));
        }
    }
}

pub fn on_move(
    conn: &ClientConnection,
    x: f64,
    y: f64,
    z: f64,
    yaw: Option<f32>,
    pitch: Option<f32>,
) {
    update_pose(conn, false, |p| {
        p.x = x;
        p.y = y;
        p.z = z;
        if let Some(y) = yaw {
            p.yaw = y;
        }
        if let Some(pi) = pitch {
            p.pitch = pi;
        }
    });
}

pub fn on_look(conn: &ClientConnection, yaw: f32, pitch: f32) {
    update_pose(conn, false, |p| {
        p.yaw = yaw;
        p.pitch = pitch;
    });
}

pub fn set_pose(conn: &ClientConnection, pose: PlayerPose) {
    update_pose(conn, true, |current| *current = pose);
}

pub(super) fn current_pose(conn: &ClientConnection) -> PlayerPose {
    conn.shared.visible_pose.lock().unwrap().current
}

fn spawn_remote(viewer: &ConnShared, subject: &ConnShared, tab_self: bool, game_mode: i32) {
    let version = viewer.version();
    let pose = subject.visible_pose.lock().unwrap().sent;
    let profile = subject.game_profile.lock().unwrap();
    let Some(uuid) = profile.uuid else { return };
    let username = profile.username.as_deref().unwrap_or("Player");
    let old_name = version.less(Version::V1_20_2).then(|| username.to_owned());
    let info = (!tab_self).then(|| PacketPlayerInfo {
        game_mode,
        username: username.to_owned(),
        uuid,
        properties: profile.properties.clone(),
        listed: false,
        display_name: profile.tab_name.clone(),
        remove: false,
    });
    drop(profile);
    if let Some(info) = info {
        viewer.send_packet(&info);
    }
    let eid = subject.visible_eid;
    if let Some(name) = old_name {
        viewer.send_packet(&PacketSpawnPlayer {
            entity_id: eid,
            uuid,
            name,
            x: pose.x,
            y: pose.y,
            z: pose.z,
            yaw: pose.yaw,
            pitch: pose.pitch,
        });
    } else {
        viewer.send_packet(&PacketSpawnEntity {
            entity_id: eid,
            uuid,
            entity_type: player_entity_type(version),
            x: pose.x,
            y: pose.y,
            z: pose.z,
            yaw: pose.yaw,
            pitch: pose.pitch,
            head_yaw: pose.yaw,
        });
    }
    viewer.send_packet(&PacketEntityHeadLook {
        entity_id: eid,
        yaw: pose.yaw,
    });
    if let Some(skin_meta) = player_skin_parts(eid, version) {
        viewer.send_packet(&skin_meta);
    }
}

fn update_pose(conn: &ClientConnection, force: bool, update: impl FnOnce(&mut PlayerPose)) {
    let config = &conn.server.config;
    let broadcast = config.player.see_others;
    if !(broadcast || config.world.pick_items && config.player.game_mode == 1) {
        return;
    }
    let change = {
        let mut pose = conn.shared.visible_pose.lock().unwrap();
        update(&mut pose.current);
        if !broadcast {
            return;
        }
        pose.take_update(force)
    };
    let Some((pose, head_changed)) = change else {
        return;
    };
    broadcast_pose(conn, pose, head_changed);
}

fn broadcast_pose(conn: &ClientConnection, pose: PlayerPose, head_changed: bool) {
    let eid = conn.shared.visible_eid;
    let head = PacketEntityHeadLook {
        entity_id: eid,
        yaw: pose.yaw,
    };
    let teleport = |version| {
        PacketTeleportEntity::new(eid, pose.x, pose.y, pose.z, pose.yaw, pose.pitch, version)
    };
    let debug = crate::server::log::is_debug();
    let mut previous_wire = None;
    let mut teleport_frame = Bytes::new();
    let mut head_frame = Bytes::new();
    for other in conn.server.connections.all_shared_arc().iter() {
        if !is_play_viewer(other, conn.shared.id) {
            continue;
        }
        let version = other.version();
        if debug {
            other.send_packet(&teleport(version));
            if head_changed {
                other.send_packet(&head);
            }
            continue;
        }
        let wire = (
            version,
            other.compression_threshold.load(Ordering::Relaxed),
            other.compression_level.load(Ordering::Relaxed),
        );
        if previous_wire != Some(wire) {
            teleport_frame = other.encode_packet(&teleport(version));
            if head_changed {
                head_frame = other.encode_packet(&head);
            }
            previous_wire = Some(wire);
        }
        other.send_framed(teleport_frame.clone());
        if head_changed {
            other.send_framed(head_frame.clone());
        }
    }
}

fn is_play_viewer(other: &ConnShared, self_id: u64) -> bool {
    other.id != self_id && other.is_play_ready()
}

#[cfg(test)]
mod tests {
    use super::{BROADCAST_MIN_INTERVAL, VisiblePose};
    use crate::connection::PlayerPose;
    use crate::packets::play::spawn_entity::player_entity_type;
    use hollow_protocol::registry::Version;

    #[test]
    fn unchanged_poses_and_head_angles_need_no_retransmission() {
        let mut state = VisiblePose::new(PlayerPose::new(0.0, 64.0, 0.0, 0.0, 0.0));
        assert!(state.take_update(true).is_none());

        state.current.x = 1.0;
        let (pose, head_changed) = state.take_update(true).unwrap();
        assert_eq!(pose.x, 1.0);
        assert!(!head_changed);

        state.current.yaw = 90.0;
        let (_, head_changed) = state.take_update(true).unwrap();
        assert!(head_changed);
        assert!(state.take_update(true).is_none());
    }

    #[test]
    fn throttled_pose_remains_pending_for_the_next_report() {
        let mut state = VisiblePose::new(PlayerPose::new(0.0, 64.0, 0.0, 0.0, 0.0));
        state.current.x = 1.0;
        state.take_update(false).unwrap();
        state.current.x = 2.0;

        let last_at = state.last_sent_at.unwrap();
        assert!(state.take_update_at(last_at, false).is_none());
        let (pose, _) = state
            .take_update_at(last_at + BROADCAST_MIN_INTERVAL, false)
            .unwrap();
        assert_eq!(pose.x, 2.0);
    }

    #[test]
    fn remote_spawn_uses_entity_packet_from_1_20_2() {
        assert!(Version::V1_19_4.less(Version::V1_20_2));
        assert_ne!(
            player_entity_type(Version::V1_21_4),
            player_entity_type(Version::V26_2)
        );
    }
}
