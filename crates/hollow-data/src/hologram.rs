// SPDX-License-Identifier: GPL-3.0-only

use crate::action::ClickAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HologramKind {
    /// Pick `modern` on 1.19.4+ and `legacy` on older clients (one config block).
    Auto,
    /// 1.19.4+ `minecraft:text_display`; older clients get armor stands unless `legacy` is set.
    TextDisplay,
    /// 1.19.4+ `minecraft:item_display`; older clients get a named armor stand unless `legacy` is set.
    ItemDisplay,
    /// Vanilla armor stand (all versions from 1.8).
    ArmorStand,
}

impl HologramKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => HologramKind::Auto,
            "item" | "item_display" | "itemdisplay" => HologramKind::ItemDisplay,
            "stand" | "armor_stand" | "armorstand" => HologramKind::ArmorStand,
            "text" | "text_display" | "textdisplay" => HologramKind::TextDisplay,
            "" => HologramKind::Auto,
            _ => HologramKind::TextDisplay,
        }
    }

    pub fn is_auto(self) -> bool {
        self == HologramKind::Auto
    }
}

/// Optional per-generation overlay inside an `auto` (or dual) hologram block.
#[derive(Clone, Debug, Default)]
pub struct HologramOverlay {
    pub kind: Option<HologramKind>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub lines: Option<Vec<String>>,
    pub billboard: Option<Billboard>,
    pub background: Option<i32>,
    pub see_through: Option<bool>,
    pub shadow: Option<bool>,
    pub line_width: Option<i32>,
    pub item: Option<String>,
    pub small: Option<bool>,
    pub marker: Option<bool>,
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
    pub modern: Option<HologramOverlay>,
    pub legacy: Option<HologramOverlay>,
}

impl Hologram {
    pub fn line_texts(&self) -> Vec<&str> {
        if self.lines.is_empty() {
            vec![self.id.as_str()]
        } else {
            self.lines.iter().map(String::as_str).collect()
        }
    }

    /// How many entity ids this block may occupy (max of both variants).
    pub fn entity_span(&self) -> i32 {
        let base = self.lines.len().max(1) as i32;
        let modern = self
            .modern
            .as_ref()
            .and_then(|o| o.lines.as_ref())
            .map(|l| l.len().max(1) as i32)
            .unwrap_or(base);
        let legacy = self
            .legacy
            .as_ref()
            .and_then(|o| o.lines.as_ref())
            .map(|l| l.len().max(1) as i32)
            .unwrap_or(base);
        modern.max(legacy).max(base)
    }

    /// Collapse `auto` + `modern`/`legacy` into a concrete hologram for this client.
    ///
    /// `modern_client` is true for protocol 1.19.4+ (text/item display available).
    pub fn resolve(&self, modern_client: bool) -> Hologram {
        let overlay = if modern_client {
            self.modern.as_ref()
        } else {
            self.legacy.as_ref()
        };

        let mut out = self.clone();
        if let Some(o) = overlay {
            if let Some(x) = o.x {
                out.x = x;
            }
            if let Some(y) = o.y {
                out.y = y;
            }
            if let Some(z) = o.z {
                out.z = z;
            }
            if let Some(yaw) = o.yaw {
                out.yaw = yaw;
            }
            if let Some(pitch) = o.pitch {
                out.pitch = pitch;
            }
            if let Some(lines) = o.lines.clone() {
                out.lines = lines;
            }
            if let Some(b) = o.billboard {
                out.billboard = b;
            }
            if let Some(bg) = o.background {
                out.background = bg;
            }
            if let Some(v) = o.see_through {
                out.see_through = v;
            }
            if let Some(v) = o.shadow {
                out.shadow = v;
            }
            if let Some(v) = o.line_width {
                out.line_width = v;
            }
            if let Some(item) = o.item.clone() {
                out.item = item;
            }
            if let Some(v) = o.small {
                out.small = v;
            }
            if let Some(v) = o.marker {
                out.marker = v;
            }
        }

        out.kind = match self.kind {
            HologramKind::Auto => overlay
                .and_then(|o| o.kind)
                .filter(|k| !k.is_auto())
                .unwrap_or_else(|| default_auto_kind(modern_client, &out)),
            HologramKind::TextDisplay | HologramKind::ItemDisplay if !modern_client => overlay
                .and_then(|o| o.kind)
                .filter(|k| !k.is_auto())
                .unwrap_or(HologramKind::ArmorStand),
            other => overlay
                .and_then(|o| o.kind)
                .filter(|k| !k.is_auto())
                .unwrap_or(other),
        };
        out.modern = None;
        out.legacy = None;
        out
    }
}

fn default_auto_kind(modern_client: bool, holo: &Hologram) -> HologramKind {
    if !modern_client {
        return HologramKind::ArmorStand;
    }
    if !holo.item.is_empty() && holo.lines.is_empty() {
        HologramKind::ItemDisplay
    } else {
        HologramKind::TextDisplay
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
        assert_eq!(HologramKind::parse("auto"), HologramKind::Auto);
    }

    #[test]
    fn billboard_center_default() {
        assert_eq!(Billboard::parse("nope").protocol(), 3);
    }

    fn base_auto() -> Hologram {
        Hologram {
            id: "welcome".into(),
            kind: HologramKind::Auto,
            entity_id: 2001,
            x: 0.5,
            y: 402.0,
            z: 0.5,
            yaw: 0.0,
            pitch: 0.0,
            lines: vec!["<gray>base".into()],
            billboard: Billboard::Center,
            background: 0x4000_0000,
            see_through: true,
            shadow: false,
            line_width: 200,
            item: String::new(),
            small: true,
            marker: true,
            on_click: ClickAction::None,
            modern: Some(HologramOverlay {
                kind: Some(HologramKind::TextDisplay),
                y: Some(403.0),
                lines: Some(vec!["<gradient:blue:white>Hollow".into()]),
                ..HologramOverlay::default()
            }),
            legacy: Some(HologramOverlay {
                kind: Some(HologramKind::ArmorStand),
                y: Some(401.0),
                lines: Some(vec!["&bHollow".into(), "&7legacy".into()]),
                ..HologramOverlay::default()
            }),
        }
    }

    #[test]
    fn auto_picks_modern_text_display() {
        let r = base_auto().resolve(true);
        assert_eq!(r.kind, HologramKind::TextDisplay);
        assert_eq!(r.y, 403.0);
        assert_eq!(r.lines, vec!["<gradient:blue:white>Hollow".to_string()]);
    }

    #[test]
    fn auto_picks_legacy_armor_stand() {
        let r = base_auto().resolve(false);
        assert_eq!(r.kind, HologramKind::ArmorStand);
        assert_eq!(r.y, 401.0);
        assert_eq!(r.lines.len(), 2);
    }

    #[test]
    fn auto_without_overlays_defaults() {
        let mut h = base_auto();
        h.modern = None;
        h.legacy = None;
        assert_eq!(h.resolve(true).kind, HologramKind::TextDisplay);
        assert_eq!(h.resolve(false).kind, HologramKind::ArmorStand);
        h.item = "nether_star".into();
        h.lines.clear();
        assert_eq!(h.resolve(true).kind, HologramKind::ItemDisplay);
    }
}
