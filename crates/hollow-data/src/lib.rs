// SPDX-License-Identifier: GPL-3.0-only

//! Shared configuration data types: namespaced keys, boss bar, title, ping
//! payload, player-info forwarding, and the transport-type selector.

pub mod action;
pub mod boss_bar;
pub mod hologram;
pub mod info_forwarding;
pub mod menu;
pub mod namespaced_key;
pub mod npc;
pub mod ping_data;
pub mod profile;
pub mod title;
pub mod transport_type;

pub use action::ClickAction;
pub use boss_bar::{BossBar, BossBarColor, BossBarDivision};
pub use hologram::{Billboard, Hologram, HologramKind, HologramOverlay};
pub use info_forwarding::{ForwardingType, InfoForwarding};
pub use menu::{Menu, MenuItem};
pub use namespaced_key::NamespacedKey;
pub use npc::Npc;
pub use ping_data::PingData;
pub use profile::ProfileProperty;
pub use title::Title;
pub use transport_type::TransportType;
