// SPDX-License-Identifier: GPL-3.0-only

use hollow_text::Component;

#[derive(Clone, Debug)]
pub struct PingData {
    pub version: Component,
    pub description: Component,
    pub protocol: i32,
    pub reply_to_status: bool,
    pub show_online_player_count: bool,
}
