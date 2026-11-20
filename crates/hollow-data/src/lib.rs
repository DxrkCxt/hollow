// SPDX-License-Identifier: GPL-3.0-only

//! Shared configuration data types: namespaced keys, boss bar, title, ping
//! payload, player-info forwarding, NPCs, holograms, menus, scoreboard, and
//! join items.

pub mod action;
pub mod boss_bar;
pub mod hologram;
pub mod info_forwarding;
pub mod join_item;
pub mod luckperms;
pub mod menu;
pub mod namespaced_key;
pub mod npc;
pub mod ping_data;
pub mod profile;
pub mod scoreboard;
pub mod title;

pub use action::ClickAction;
pub use boss_bar::{BossBar, BossBarColor, BossBarDivision};
pub use hologram::{
    Billboard, DisplayOverlay, DisplayParams, Hologram, HologramKind, HologramOverlay,
    ItemTransform, Quatf, TextAlign, Vec3f,
};
pub use info_forwarding::{ForwardingType, InfoForwarding};
pub use join_item::{JoinItem, JoinItems, bukkit_to_protocol, protocol_to_bukkit};
pub use luckperms::{LuckPermsSettings, ScoreboardTeamsSettings};
pub use menu::{Menu, MenuItem};
pub use namespaced_key::NamespacedKey;
pub use npc::Npc;
pub use ping_data::PingData;
pub use profile::ProfileProperty;
pub use scoreboard::{Scoreboard, ScoreboardLine, ScoreboardSettings};
pub use title::Title;
