// SPDX-License-Identifier: GPL-3.0-only

//! Port of CmdConn.

use std::sync::Arc;

use crate::server::HollowServer;
use crate::server::log;

pub fn execute(server: &Arc<HollowServer>) {
    log::info(format!("Connections: {}", server.connections.count()));
}
