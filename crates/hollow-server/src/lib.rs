// SPDX-License-Identifier: GPL-3.0-only

//! Hollow server runtime: protocol packets, the per-connection read/write pipeline,
//! the accept loop and keep-alive ticker, configuration loading, console commands, and
//! player-info forwarding (legacy / BungeeGuard / Velocity modern).

pub mod actions;
pub mod configuration;
pub mod connection;
pub mod constants;
pub mod forwarding;
pub mod interact;
pub mod packets;
pub mod placeholders;
pub mod server;

pub use connection::{ClientConnection, ConnShared, GameProfile, PacketSnapshots};
pub use server::{Connections, LimboServer};
