// SPDX-License-Identifier: GPL-3.0-only

use crate::action::ClickAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HologramKind {
    /// 1.19.4+ `minecraft:text_display`; older clients get armor stands.
    TextDisplay,
    /// 1.19.4+ `minecraft:item_display`; older clients get a named armor stand.
    ItemDisplay,
    /// Vanilla armor stand (all versions from 1.8).
    ArmorStand,
}

impl HologramKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "item" | "item_display" | "itemdisplay" => HologramKind::ItemDisplay,
            "stand" | "armor_stand" | "armorstand" => HologramKind::ArmorStand,
            _ => HologramKind::TextDisplay,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Billboard {
    Fixed,
    Vertical,
    Horizontal,
    Center,
}

impl Billboard {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fixed" => Billboard::Fixed,
            "vertical" => Billboard::Vertical,
            "horizontal" => Billboard::Horizontal,
            _ => Billboard::Center,
        }
    }

    pub fn protocol(self) -> u8 {
        match self {
            Billboard::Fixed => 0,
            Billboard::Vertical => 1,
            Billboard::Horizontal => 2,
            Billboard::Center => 3,
        }
    }
}

/// A world-space hologram: text_display, item_display, or armor stand.
#[derive(Clone, Debug)]
pub struct Hologram {
    pub id: String,
    pub kind: HologramKind,
    pub entity_id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub lines: Vec<String>,
    pub billboard: Billboard,
    pub background: i32,
    pub see_through: bool,
    pub shadow: bool,
    pub line_width: i32,
    pub item: String,
    pub small: bool,
    pub marker: bool,
    pub on_click: ClickAction,
}

impl Hologram {
    pub fn line_texts(&self) -> Vec<&str> {
        if self.lines.is_empty() {
            vec![self.id.as_str()]
        } else {
            self.lines.iter().map(String::as_str).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_aliases() {
        assert_eq!(
            HologramKind::parse("text_display"),
            HologramKind::TextDisplay
        );
        assert_eq!(HologramKind::parse("ITEM"), HologramKind::ItemDisplay);
        assert_eq!(HologramKind::parse("stand"), HologramKind::ArmorStand);
    }

    #[test]
    fn billboard_center_default() {
        assert_eq!(Billboard::parse("nope").protocol(), 3);
    }
}
