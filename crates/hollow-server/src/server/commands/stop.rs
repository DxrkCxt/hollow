// SPDX-License-Identifier: GPL-3.0-only

//! Port of CmdStop.

use std::sync::Arc;

use crate::server::HollowServer;

pub fn execute(server: &Arc<HollowServer>) {
    server.request_shutdown();
}
