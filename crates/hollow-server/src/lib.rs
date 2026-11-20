// SPDX-License-Identifier: GPL-3.0-only

//! Hollow server runtime: the tokio accept loop, per-connection pipeline,
//! YAML configuration, info forwarding, and the `play` facade (tab, LuckPerms,
//! commands, world entities).

pub mod configuration;
pub mod connection;
pub mod constants;
pub mod forwarding;
pub mod packets;
pub mod placeholders;
pub mod play;
pub mod server;
mod skins;
pub mod time;

pub use connection::{ClientConnection, ConnShared, GameProfile, PacketSnapshots};
pub use server::{Connections, HollowServer};
