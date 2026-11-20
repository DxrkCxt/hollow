// SPDX-License-Identifier: GPL-3.0-only

//! YAML configuration: load, overlays, and typed `config.yml`.

mod bootstrap;
mod error;
mod features;
mod floodgate;
mod hollow_config;
mod overlay;
mod settings;
mod world;
mod yaml;

pub use error::ConfigError;
pub use floodgate::FloodgateSettings;
pub use hollow_config::HollowConfig;
pub use overlay::{Overlay, env_overlays};
pub use settings::{
    PlayerSettings, PresentationSettings, SpawnSettings, TrafficSettings, WorldBorderSettings,
    WorldSettings,
};
