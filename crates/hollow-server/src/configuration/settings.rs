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
}
