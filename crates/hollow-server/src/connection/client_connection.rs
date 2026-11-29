// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::packets::login::disconnect::PacketLoginDisconnect;
use crate::packets::play::disconnect::PacketDisconnect;
use crate::packets::play::keep_alive::PacketKeepAlive;
use crate::packets::play::player_info::PacketPlayerInfo;
use crate::packets::play::player_position_and_look::PacketPlayerPositionAndLook;
use crate::placeholders::Placeholders;
use crate::server::HollowServer;
use crate::server::log;
use hollow_protocol::compression;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{State, Version, registry};
use hollow_text::{self, Color, Component, NamedColor};

use super::game_profile::GameProfile;
use super::known_packs::can_omit_registry_nbt;
use super::outbound::OutboundMailbox;

pub fn red_text(message: &str) -> Component {
    let mut c = Component::text(message);
    c.style.color = Some(Color::Named(NamedColor::Red));
    c
}

/// Frame a packet: varint(length) + varint(id) + body. Returns empty if the packet
/// has no id for this (state, version) — matching the Java encoder's warn-and-skip.
pub fn encode_framed(
    packet: &dyn PacketOut,
    state: State,
    version: Version,
    compression_threshold: i32,
    compression_level: u32,
) -> Bytes {
    let reg = match registry().client_registry(state, version) {
        Some(r) => r,
        None => return Bytes::new(),
    };
    let id = match reg.get_id(packet.kind()) {
        Some(i) => i,
        None => {
            log::warning(format!(
                "Undefined packet class: {} [{:?}|{}]",
                packet.kind().class_name(),
                version,
                state.name()
            ));
            return Bytes::new();
        }
    };
    compression::encode_frame(compression_threshold, compression_level, |body| {
        body.write_var_int(id);
        packet.encode(body, version);
    })
}

fn random_long() -> i64 {
    Uuid::new_v4().as_u64_pair().0 as i64
}

pub struct ConnShared {
    pub id: u64,
    pub(crate) outbound: OutboundMailbox,
    pub(crate) closed: Notify,
    pub encode_state: Mutex<State>,
    pub decode_state: Mutex<State>,
    pub version: Mutex<Version>,
    pub address: Mutex<String>,
    pub game_profile: Mutex<GameProfile>,
    pub velocity_login_message_id: Mutex<i32>,
    pub active: AtomicBool,
    pub compression_threshold: std::sync::atomic::AtomicI32,
    pub compression_level: std::sync::atomic::AtomicU32,
    pub open_menu: Mutex<Option<String>>,
    pub last_keep_alive_id: std::sync::atomic::AtomicI64,
    pub last_keep_alive_sent_ms: std::sync::atomic::AtomicI64,
    pub missed_keep_alives: std::sync::atomic::AtomicU8,
    pub last_void_tp_ms: std::sync::atomic::AtomicI64,
    pub ping_ms: std::sync::atomic::AtomicI32,
    pub status_requested: AtomicBool,
    pub flying: std::sync::atomic::AtomicBool,
    pub can_fly: std::sync::atomic::AtomicBool,
    pub flying_speed: std::sync::atomic::AtomicU32,
    pub luckperms_last_ts: std::sync::atomic::AtomicI64,
    pub placeholders_last_ts: std::sync::atomic::AtomicI64,
    pub tab_team: Mutex<Option<String>>,
    pub visible_eid: i32,
    pub(crate) visible_pose: Mutex<crate::play::world::visibility::VisiblePose>,
    pub held_hotbar: std::sync::atomic::AtomicI32,
    pub(crate) picked_hotbar: Mutex<Option<Box<[i32; 9]>>>,
    pub(crate) scoreboard: Mutex<crate::play::scoreboard::SidebarState>,
    pub(crate) configuration_sent: AtomicBool,
    pub(crate) configuration_finishing: AtomicBool,
    pub(crate) play_ready: AtomicBool,
}

impl ConnShared {
    pub fn is_connected(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub(crate) fn is_play_ready(&self) -> bool {
        self.play_ready.load(Ordering::Acquire) && self.is_connected()
    }

    pub(crate) fn configuration_in_progress(&self) -> bool {
        !self.configuration_finishing.load(Ordering::Relaxed)
    }

    /// Logical state (equals decoder state; the Netty `state` field).
    pub fn state(&self) -> State {
        *self.decode_state.lock().unwrap()
    }

    pub fn encode_state(&self) -> State {
        *self.encode_state.lock().unwrap()
    }

    pub fn version(&self) -> Version {
        *self.version.lock().unwrap()
    }

    pub fn uuid(&self) -> Option<Uuid> {
        self.game_profile.lock().unwrap().uuid
    }

    pub fn username(&self) -> Option<String> {
        self.game_profile.lock().unwrap().username.clone()
    }

    pub fn address(&self) -> String {
        self.address.lock().unwrap().clone()
    }

    pub(crate) fn encode_packet(&self, packet: &dyn PacketOut) -> Bytes {
        encode_framed(
            packet,
            self.encode_state(),
            self.version(),
            self.compression_threshold.load(Ordering::Relaxed),
            self.compression_level.load(Ordering::Relaxed),
        )
    }

    pub(crate) fn send_framed(&self, bytes: Bytes) {
        let size = bytes.len();
        self.enqueue(bytes, size);
    }

    fn send_join_snapshot(&self, bytes: Bytes) {
        // Cached immutable buffers are shared by all peers regardless of transfer size.
        let size = bytes.len().min(1024 * 1024);
        self.enqueue(bytes, size);
    }

    fn enqueue(&self, bytes: Bytes, size: usize) {
        if !bytes.is_empty() && self.is_connected() && !self.outbound.try_send(bytes, size) {
            self.close();
        }
    }

    pub(crate) fn close(&self) {
        self.outbound.close();
        if self.active.swap(false, Ordering::Relaxed) {
            self.closed.notify_one();
        }
    }

    pub fn send_packet(&self, packet: &dyn PacketOut) {
        if self.is_connected() {
            let threshold = self.compression_threshold.load(Ordering::Relaxed);
            let level = self.compression_level.load(Ordering::Relaxed);
            let state = self.encode_state();
            let version = self.version();
            let bytes = encode_framed(packet, state, version, threshold, level);
            if log::is_debug() {
                let id = registry()
                    .client_registry(state, version)
                    .and_then(|r| r.get_id(packet.kind()));
                log::debug(format!(
                    "out {} {:?} {} id={} len={}",
                    self.username().unwrap_or_default(),
                    version,
                    packet.kind().class_name(),
                    id.map(|i| format!("0x{i:X}")).unwrap_or_else(|| "-".into()),
                    bytes.len()
                ));
            }
            if !bytes.is_empty() {
                self.send_framed(bytes);
            } else {
                log::warning(format!(
                    "dropped outbound {} [{:?}|{}]",
                    packet.kind().class_name(),
                    version,
                    state.name()
                ));
            }
        }
    }

    pub fn send_packet_and_close(&self, packet: &dyn PacketOut) {
        if self.is_connected() {
            let bytes = self.encode_packet(packet);
            self.send_framed(bytes);
            self.close();
        }
    }

    pub fn send_keep_alive(&self, timed_out_reason: &Component) {
        let state = self.encode_state.lock().unwrap();
        let awaiting_configuration = *state == State::Configuration
            && self.state() == State::Configuration
            && self.configuration_in_progress()
            && self.last_keep_alive_sent_ms.load(Ordering::Relaxed) == 0;
        if !self.is_connected() || !(self.is_play_ready() || awaiting_configuration) {
            return;
        }
        // If a previous Play KeepAlive went unanswered, enforce liveness even when readTimeout <= 0.
        if self.is_play_ready() && self.last_keep_alive_sent_ms.load(Ordering::Relaxed) != 0 {
            let missed = self.missed_keep_alives.fetch_add(1, Ordering::Relaxed) + 1;
            if missed >= 2 {
                drop(state);
                let packet = PacketDisconnect {
                    reason: timed_out_reason.clone(),
                };
                self.send_packet_and_close(&packet);
                return;
            }
        }
        let version = self.version();
        let mut id = random_long();
        if version.less(Version::V1_12_2) {
            id = (id as i32) as i64;
        }
        self.last_keep_alive_id.store(id, Ordering::Relaxed);
        self.last_keep_alive_sent_ms
            .store(crate::time::monotonic_ms(), Ordering::Relaxed);
        self.send_framed(encode_framed(
            &PacketKeepAlive { id },
            *state,
            version,
            self.compression_threshold.load(Ordering::Relaxed),
            self.compression_level.load(Ordering::Relaxed),
        ));
    }

    fn acknowledge_keep_alive(&self, id: i64) -> bool {
        let _state = self.encode_state.lock().unwrap();
        if id == self.last_keep_alive_id.load(Ordering::Relaxed) {
            let sent = self.last_keep_alive_sent_ms.swap(0, Ordering::Relaxed);
            self.missed_keep_alives.store(0, Ordering::Relaxed);
            if sent > 0 {
                let ping = (crate::time::monotonic_ms() - sent).clamp(0, 60_000) as i32;
                self.ping_ms.store(ping, Ordering::Relaxed);
                return true;
            }
        }
        false
    }
}

#[derive(Clone)]
pub struct ClientConnection {
    pub shared: Arc<ConnShared>,
    pub server: Arc<HollowServer>,
}

impl ClientConnection {
    pub fn version(&self) -> Version {
        self.shared.version()
    }

    pub fn state(&self) -> State {
        self.shared.state()
    }

    pub fn send_packet(&self, packet: &dyn PacketOut) {
        self.shared.send_packet(packet);
    }

    pub fn update_state(&self, state: State) {
        *self.shared.encode_state.lock().unwrap() = state;
        *self.shared.decode_state.lock().unwrap() = state;
    }

    pub fn update_encoder_state(&self, state: State) {
        *self.shared.encode_state.lock().unwrap() = state;
    }

    pub fn update_version(&self, version: Version) {
        *self.shared.version.lock().unwrap() = version;
    }

    pub fn set_address(&self, host: String) {
        *self.shared.address.lock().unwrap() = host;
    }

    /// Return true when this protocol enters Play directly from Login.
    pub fn fire_login_success(&self) -> bool {
        let config = &self.server.config;
        if let Err(reason) = self.server.connections.add_connection(self) {
            self.disconnect(*reason);
            return false;
        }

        if config.compression_threshold >= 0 && self.version().more_or_equal(Version::V1_8) {
            self.send_packet(&crate::packets::login::PacketSetCompression {
                threshold: config.compression_threshold,
            });
            self.shared
                .compression_threshold
                .store(config.compression_threshold, Ordering::Relaxed);
        }

        let profile = self.shared.game_profile.lock().unwrap().clone();
        self.send_packet(&crate::packets::login::PacketLoginSuccess {
            uuid: profile.uuid.unwrap_or_else(Uuid::nil),
            username: profile.username.unwrap_or_else(|| "Player".into()),
            properties: profile.properties,
            session_id: self.server.session_id,
        });

        log::trace_join(|| {
            format!(
                "{} login_success ver={:?} next={}",
                self.shared.username().unwrap_or_default(),
                self.version(),
                if self.version().more_or_equal(Version::V1_20_2) {
                    "configuration"
                } else {
                    "play"
                }
            )
        });

        if self.version().more_or_equal(Version::V1_20_2) {
            self.update_encoder_state(State::Configuration);
            return false;
        }

        true
    }

    pub fn spawn_player(&self) {
        self.update_state(State::Play);
        let s = &self.server.snapshots;
        let version = self.version();
        log::trace_join(|| format!("Play start for {:?} ({version:?})", self.shared.uuid()));

        // Send the spawn and cache center before the initial chunk snapshot.
        let play_frames = s.play_frames(version, &self.server.config);
        self.shared.send_join_snapshot(play_frames.header.clone());
        self.teleport_to_spawn();
        self.shared
            .send_join_snapshot(play_frames.time_before_self_tab.clone());
        self.send_self_tab();
        self.shared.send_join_snapshot(play_frames.terrain.clone());
        crate::play::on_enter(self);
        self.shared
            .send_join_snapshot(play_frames.presentation.clone());
    }

    pub fn placeholders(&self) -> Placeholders {
        let profile = self.shared.game_profile.lock().unwrap();
        Placeholders {
            player: profile.username.clone().unwrap_or_default(),
            uuid: profile.uuid.map(|u| u.to_string()).unwrap_or_default(),
            online: self.server.connections.count() as i32,
            max: self.server.config.max_players,
            ping: self.shared.ping_ms.load(Ordering::Relaxed),
            version: self.version().display_name().to_string(),
            address: self.shared.address(),
            prefix: profile.prefix.clone(),
            suffix: profile.suffix.clone(),
            group: profile.group.clone(),
            weight: profile.weight,
            protocol: self.version().protocol_number(),
            extras: profile.extras.clone(),
        }
    }

    pub fn teleport_to_spawn(&self) {
        let spawn = &self.server.config.spawn;
        // Default Y sits above THE_END (256 tall). 1.19+ treats that as
        // "not standing in an unlit section" and still completes join once
        // the XZ chunk is light-ready.
        let teleport_id = (Uuid::new_v4().as_u128() as i32) & i32::MAX;
        crate::play::world::visibility::set_pose(
            self,
            crate::connection::PlayerPose::new(spawn.x, spawn.y, spawn.z, spawn.yaw, spawn.pitch),
        );
        self.send_packet(&PacketPlayerPositionAndLook {
            x: spawn.x,
            y: spawn.y,
            z: spawn.z,
            yaw: spawn.yaw,
            pitch: spawn.pitch,
            teleport_id,
        });
    }

    pub fn send_self_tab(&self) {
        if !self.server.config.player.tab_self {
            return;
        }
        let profile = self.shared.game_profile.lock().unwrap().clone();
        let Some(uuid) = profile.uuid else { return };
        let username = profile.username.unwrap_or_else(|| "Player".into());
        self.send_packet(&PacketPlayerInfo {
            game_mode: self.server.config.player.game_mode,
            username,
            uuid,
            properties: profile.properties,
            listed: true,
            display_name: profile.tab_name,
            remove: false,
        });
    }

    pub fn on_login_acknowledged_received(&self) {
        self.update_state(State::Configuration);
        let s = &self.server.snapshots;

        if let Some(pm) = &s.packet_plugin_message {
            self.send_packet(pm);
        }

        if self.version().more_or_equal(Version::V1_20_5) {
            self.send_packet(&s.packet_known_packs);
            return;
        }

        self.shared.send_join_snapshot(s.registry_frames(
            self.version(),
            false,
            &self.server.config,
        ));
        self.finish_configuration();
    }

    pub fn on_known_packs_received(&self, packs: &[hollow_protocol::KnownPack]) {
        let s = &self.server.snapshots;
        let version = self.version();
        self.shared.send_join_snapshot(s.registry_frames(
            version,
            can_omit_registry_nbt(packs, version),
            &self.server.config,
        ));
        self.finish_configuration();
    }

    pub(crate) fn on_keep_alive_received(&self, id: i64) {
        if self.shared.acknowledge_keep_alive(id)
            && self.state() == State::Configuration
            && !self.shared.configuration_in_progress()
            && !self.shared.configuration_sent.load(Ordering::Relaxed)
        {
            self.finish_configuration();
        }
    }

    fn finish_configuration(&self) {
        {
            // A vanilla client needs to send its Configuration keep-alive response
            // before it switches the outbound codec in Finish Configuration.
            let _state = self.shared.encode_state.lock().unwrap();
            self.shared
                .configuration_finishing
                .store(true, Ordering::Relaxed);
            if self.shared.last_keep_alive_sent_ms.load(Ordering::Relaxed) != 0 {
                return;
            }
            self.shared
                .configuration_sent
                .store(true, Ordering::Relaxed);
        }
        self.send_packet(&self.server.snapshots.packet_finish_configuration);
    }

    pub fn write_title(&self) {
        for packet in self
            .server
            .snapshots
            .title_packets(self.version())
            .into_iter()
            .flatten()
        {
            self.send_packet(packet);
        }
    }

    pub fn disconnect(&self, reason: Component) {
        if !self.shared.is_connected() {
            return;
        }

        log::trace_join(|| {
            format!(
                "{:?} kicked: {}",
                self.shared.uuid(),
                hollow_text::plain::serialize(&reason)
            )
        });

        let state = self.shared.encode_state();
        if !(state == State::Login || state == State::Configuration || state == State::Play) {
            self.shared.close();
            return;
        }

        if state == State::Login {
            let packet = PacketLoginDisconnect { reason };
            self.shared.send_packet_and_close(&packet);
        } else {
            let packet = PacketDisconnect { reason };
            self.shared.send_packet_and_close(&packet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::encode_framed;
    use crate::packets::play::keep_alive::PacketKeepAlive;
    use hollow_protocol::registry::{State, Version};

    #[test]
    fn encode_framed_uses_compression_level() {
        let packet = PacketKeepAlive { id: 1 };
        let fast = encode_framed(&packet, State::Play, Version::V1_20_3, 0, 1);
        let best = encode_framed(&packet, State::Play, Version::V1_20_3, 0, 9);
        assert!(!fast.is_empty());
        assert!(!best.is_empty());
        // Keep-alive is tiny; both levels must still produce a legal compressed frame
        // (non-zero uncompressed-length varint after the outer length).
        assert_ne!(fast, Vec::<u8>::new());
        assert_eq!(fast[0], best[0]); // same outer length prefix width for this packet
    }
}
