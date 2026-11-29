// SPDX-License-Identifier: GPL-3.0-only

//! Grouped `config.yml` sections so `HollowConfig` is not a flat bag of fields.

use std::path::PathBuf;

use hollow_data::{BossBar, Title};
use hollow_text::Component;

#[derive(Clone, Debug)]
pub struct SpawnSettings {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

impl SpawnSettings {
    pub fn default_lobby() -> Self {
        Self {
            x: 0.5,
            y: 400.0,
            z: 0.5,
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct WorldSettings {
    pub view_distance: i32,
    pub hardcore: bool,
    pub time: i64,
    pub lock_time: bool,
    pub min_y: f64,
    pub void_teleport: bool,
    pub void_message: Component,
    pub void_message_template: String,
    pub schematic_path: Option<PathBuf>,
    pub border: Option<WorldBorderSettings>,
    pub pick_items: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct WorldBorderSettings {
    pub center_x: f64,
    pub center_z: f64,
    pub diameter: f64,
    pub warning_distance: i32,
    pub warning_time: i32,
}

impl WorldBorderSettings {
    pub(crate) const ABSOLUTE_MAX_SIZE: i32 = 29_999_984;

    pub(crate) fn contains(self, x: f64, z: f64) -> bool {
        let radius = self.diameter * 0.5;
        let max = f64::from(Self::ABSOLUTE_MAX_SIZE);
        (x - self.center_x).abs() <= radius
            && (z - self.center_z).abs() <= radius
            && x.abs() <= max
            && z.abs() <= max
    }
}

#[derive(Clone, Debug)]
pub struct PlayerSettings {
    pub game_mode: i32,
    pub flying: bool,
    pub allow_flight: bool,
    pub flying_speed: f32,
    pub tab_self: bool,
    pub entity_id: i32,
    pub see_others: bool,
    pub reduced_debug_info: bool,
}

#[derive(Clone, Debug)]
pub struct TrafficSettings {
    pub enable: bool,
    pub max_packet_size: i32,
    pub interval: f64,
    pub max_packet_rate: f64,
    pub max_packet_bytes_rate: f64,
}

#[derive(Clone, Debug)]
pub struct PresentationSettings {
    pub use_brand_name: bool,
    pub use_join_message: bool,
    pub use_boss_bar: bool,
    pub use_title: bool,
    pub use_player_list: bool,
    pub use_header_and_footer: bool,
    pub use_action_bar: bool,
    pub brand_name: Component,
    pub join_message: Component,
    pub boss_bar: Option<BossBar>,
    pub title: Option<Title>,
    pub player_list_username: String,
    pub player_list_header: Component,
    pub player_list_footer: Component,
    pub action_bar: Component,
    pub action_bar_template: String,
}

#[derive(Clone, Debug)]
pub struct KickMessages {
    pub server_full: Component,
    pub already_connected: Component,
    pub missing_profile: Component,
    pub timed_out: Component,
    pub unsupported_version: Component,
    pub transfers_disabled: Component,
    pub invalid_handshake: Component,
    pub invalid_username: Component,
    pub proxy_required: Component,
    pub velocity_required: Component,
    pub velocity_verify_failed: Component,
    pub modern_forwarding_version: Component,
    pub bungee_guard_invalid: Component,
    pub floodgate_verify_failed: Component,
    pub floodgate_transport_mismatch: Component,
    pub floodgate_identity_mismatch: Component,
}

impl Default for KickMessages {
    fn default() -> Self {
        Self {
            server_full: hollow_text::parse("<red>Too many players connected"),
            already_connected: hollow_text::parse(
                "<red>A player with this profile is already connected",
            ),
            missing_profile: hollow_text::parse("<red>Missing player profile"),
            timed_out: hollow_text::parse("<red>Timed out"),
            unsupported_version: hollow_text::parse("<red>Unsupported client version"),
            transfers_disabled: hollow_text::parse("<red>This server does not accept transfers"),
            invalid_handshake: hollow_text::parse("<red>Invalid handshake intent!"),
            invalid_username: hollow_text::parse("<red>Invalid username"),
            proxy_required: hollow_text::parse(
                "<red>You've enabled player info forwarding. You need to connect with proxy",
            ),
            velocity_required: hollow_text::parse("<red>You need to connect with Velocity"),
            velocity_verify_failed: hollow_text::parse("<red>Can't verify forwarded player info"),
            modern_forwarding_version: hollow_text::parse(
                "<red>Velocity modern forwarding requires Minecraft 1.13 or newer",
            ),
            bungee_guard_invalid: hollow_text::parse(
                "<red>Invalid BungeeGuard token or handshake format",
            ),
            floodgate_verify_failed: hollow_text::parse("<red>Can't verify Floodgate player info"),
            floodgate_transport_mismatch: hollow_text::parse(
                "<red>Floodgate transport does not match the server forwarding mode",
            ),
            floodgate_identity_mismatch: hollow_text::parse(
                "<red>Forwarded player identity does not match Floodgate",
            ),
        }
    }
}
