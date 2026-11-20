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
    pub display: DisplayOverlay,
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

/// Three floats used by Display translation / scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3f {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3f {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };

    pub fn splat(v: f32) -> Self {
        Self { x: v, y: v, z: v }
    }

    pub fn is_zero(self) -> bool {
        self == Self::ZERO
    }

    pub fn is_one(self) -> bool {
        self == Self::ONE
    }
}

/// Display left/right rotation (xyzw).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quatf {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quatf {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub fn is_identity(self) -> bool {
        self == Self::IDENTITY
    }

    /// Intrinsic XYZ Euler, degrees — JOML `rotationXYZ`.
    pub fn from_euler_deg(x: f32, y: f32, z: f32) -> Self {
        let (sx, cx) = (x.to_radians() * 0.5).sin_cos();
        let (sy, cy) = (y.to_radians() * 0.5).sin_cos();
        let (sz, cz) = (z.to_radians() * 0.5).sin_cos();
        Self {
            x: sx * cy * cz + cx * sy * sz,
            y: cx * sy * cz - sx * cy * sz,
            z: cx * cy * sz + sx * sy * cz,
            w: cx * cy * cz - sx * sy * sz,
        }
    }
}

/// Text Display alignment (bits 3–4 of style flags).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Center,
    Left,
    Right,
}

impl TextAlign {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "left" => TextAlign::Left,
            "right" => TextAlign::Right,
            _ => TextAlign::Center,
        }
    }

    pub fn flag_bits(self) -> u8 {
        match self {
            TextAlign::Center => 0,
            TextAlign::Left => 0x08,
            TextAlign::Right => 0x10,
        }
    }
}

/// Item Display transform (metadata index 24).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemTransform {
    None = 0,
    ThirdPersonLeftHand = 1,
    ThirdPersonRightHand = 2,
    FirstPersonLeftHand = 3,
    FirstPersonRightHand = 4,
    Head = 5,
    Gui = 6,
    Ground = 7,
    #[default]
    Fixed = 8,
}

impl ItemTransform {
    pub fn parse(raw: &str) -> Self {
        let key = raw.trim().to_ascii_lowercase().replace('-', "_");
        match key.as_str() {
            "none" => ItemTransform::None,
            "third_person_left_hand" | "thirdperson_lefthand" | "third_person_left" => {
                ItemTransform::ThirdPersonLeftHand
            }
            "third_person_right_hand"
            | "thirdperson_righthand"
            | "third_person"
            | "third_person_right" => ItemTransform::ThirdPersonRightHand,
            "first_person_left_hand" | "firstperson_lefthand" | "first_person_left" => {
                ItemTransform::FirstPersonLeftHand
            }
            "first_person_right_hand"
            | "firstperson_righthand"
            | "first_person"
            | "first_person_right" => ItemTransform::FirstPersonRightHand,
            "head" => ItemTransform::Head,
            "gui" => ItemTransform::Gui,
            "ground" => ItemTransform::Ground,
            _ => ItemTransform::Fixed,
        }
    }

    pub fn protocol(self) -> u8 {
        self as u8
    }
}

/// 1.19.4+ Display extras (ignored on armor-stand fallback).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayParams {
    pub translation: Vec3f,
    pub scale: Vec3f,
    pub left_rotation: Quatf,
    pub right_rotation: Quatf,
    pub brightness: i32,
    pub view_range: f32,
    pub shadow_radius: f32,
    pub shadow_strength: f32,
    pub width: f32,
    pub height: f32,
    pub glow_color: i32,
    pub opacity: u8,
    pub alignment: TextAlign,
    /// `None` = default background iff `background` is the vanilla 0x40000000.
    pub default_background: Option<bool>,
    pub item_transform: ItemTransform,
}

impl Default for DisplayParams {
    fn default() -> Self {
        Self {
            translation: Vec3f::ZERO,
            scale: Vec3f::ONE,
            left_rotation: Quatf::IDENTITY,
            right_rotation: Quatf::IDENTITY,
            brightness: -1,
            view_range: 1.0,
            shadow_radius: 0.0,
            shadow_strength: 1.0,
            width: 0.0,
            height: 0.0,
            glow_color: -1,
            opacity: 0xFF,
            alignment: TextAlign::Center,
            default_background: None,
            item_transform: ItemTransform::Fixed,
        }
    }
}

impl DisplayParams {
    pub fn overlay(self, o: &DisplayOverlay) -> Self {
        Self {
            translation: o.translation.unwrap_or(self.translation),
            scale: o.scale.unwrap_or(self.scale),
            left_rotation: o.left_rotation.unwrap_or(self.left_rotation),
            right_rotation: o.right_rotation.unwrap_or(self.right_rotation),
            brightness: o.brightness.unwrap_or(self.brightness),
            view_range: o.view_range.unwrap_or(self.view_range),
            shadow_radius: o.shadow_radius.unwrap_or(self.shadow_radius),
            shadow_strength: o.shadow_strength.unwrap_or(self.shadow_strength),
            width: o.width.unwrap_or(self.width),
            height: o.height.unwrap_or(self.height),
            glow_color: o.glow_color.unwrap_or(self.glow_color),
            opacity: o.opacity.unwrap_or(self.opacity),
            alignment: o.alignment.unwrap_or(self.alignment),
            default_background: o.default_background.or(self.default_background),
            item_transform: o.item_transform.unwrap_or(self.item_transform),
        }
    }
}

/// Sparse overlay for [`DisplayParams`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DisplayOverlay {
    pub translation: Option<Vec3f>,
    pub scale: Option<Vec3f>,
    pub left_rotation: Option<Quatf>,
    pub right_rotation: Option<Quatf>,
    pub brightness: Option<i32>,
    pub view_range: Option<f32>,
    pub shadow_radius: Option<f32>,
    pub shadow_strength: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub glow_color: Option<i32>,
    pub opacity: Option<u8>,
    pub alignment: Option<TextAlign>,
    pub default_background: Option<bool>,
    pub item_transform: Option<ItemTransform>,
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
    pub display: DisplayParams,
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
            out.display = out.display.overlay(&o.display);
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

    /// Text Display style flags (index 27): shadow, see-through, default bg, alignment.
    pub fn text_style_flags(&self) -> u8 {
        let mut flags = 0u8;
        if self.shadow {
            flags |= 0x01;
        }
        if self.see_through {
            flags |= 0x02;
        }
        let default_bg = self
            .display
            .default_background
            .unwrap_or(self.background == 0x4000_0000);
        if default_bg {
            flags |= 0x04;
        }
        flags |= self.display.alignment.flag_bits();
        flags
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
            display: DisplayParams::default(),
            on_click: ClickAction::None,
            modern: Some(HologramOverlay {
                kind: Some(HologramKind::TextDisplay),
                y: Some(403.0),
                lines: Some(vec!["<gradient:blue:white>Hollow".into()]),
                shadow: Some(true),
                display: DisplayOverlay {
                    scale: Some(Vec3f::splat(1.5)),
                    alignment: Some(TextAlign::Left),
                    shadow_radius: Some(0.25),
                    ..DisplayOverlay::default()
                },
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
        assert!(r.shadow);
        assert_eq!(r.display.scale, Vec3f::splat(1.5));
        assert_eq!(r.display.alignment, TextAlign::Left);
        assert!((r.display.shadow_radius - 0.25).abs() < f32::EPSILON);
        assert_eq!(r.text_style_flags() & 0x01, 0x01);
        assert_eq!(r.text_style_flags() & 0x08, 0x08);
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
