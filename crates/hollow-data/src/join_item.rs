// SPDX-License-Identifier: GPL-3.0-only

use crate::action::ClickAction;

/// ItemJoin-style item given on join (Bukkit slot numbers).
#[derive(Clone, Debug)]
pub struct JoinItem {
    pub slot: i16,
    pub material: String,
    pub name: String,
    pub lore: Vec<String>,
    pub amount: i32,
    pub on_click: ClickAction,
}

impl JoinItem {
    /// Protocol player-inventory slot for this Bukkit/ItemJoin slot.
    pub fn protocol_slot(&self) -> i16 {
        bukkit_to_protocol(self.slot)
    }
}

/// 0–8 hotbar, 9–35 main, 36–39 armor (boots..helmet), 40 offhand (ItemJoin / Bukkit).
pub fn bukkit_to_protocol(slot: i16) -> i16 {
    match slot {
        0..=8 => 36 + slot,
        9..=35 => slot,
        // Bukkit 36=boots, 37=leggings, 38=chestplate, 39=helmet;
        // Protocol window 0: 5=helmet, 6=chestplate, 7=leggings, 8=boots.
        36..=39 => 8 - (slot - 36),
        40 => 45,
        other => other,
    }
}

/// Map a clicked protocol slot (window 0) back to a Bukkit slot.
pub fn protocol_to_bukkit(slot: i16) -> i16 {
    match slot {
        36..=44 => slot - 36,
        45 => 40,
        5..=8 => 39 - (slot - 5),
        other => other,
    }
}

#[derive(Clone, Debug, Default)]
pub struct JoinItems {
    pub enable: bool,
    pub locked: bool,
    pub items: Vec<JoinItem>,
}
