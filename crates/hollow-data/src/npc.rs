// SPDX-License-Identifier: GPL-3.0-only

use crate::action::ClickAction;

/// A fake-player NPC spawned in the limbo world.
#[derive(Clone, Debug)]
pub struct Npc {
    pub id: String,
    pub entity_id: i32,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub skin_name: Option<String>,
    pub skin_value: Option<String>,
    pub skin_signature: Option<String>,
    pub on_click: ClickAction,
}

impl Npc {
    pub fn display_name(&self) -> &str {
        let t = self.name.trim();
        if t.is_empty() { &self.id } else { t }
    }
}
