// SPDX-License-Identifier: GPL-3.0-only

//! Dimension types, Sponge schematic worlds, per-version item IDs, and the
//! embedded codec/tags registry.

pub mod block_palette;
pub mod dimension;
pub mod dimension_registry;
pub mod dimension_type;
pub mod item_palette;
pub mod schematic;
pub mod schematic_light;
pub mod versioned_dimension;

pub use dimension::Dimension;
pub use dimension_registry::DimensionRegistry;
pub use dimension_type::DimensionType;
pub use item_palette::{item_id, known_item_id, legacy_item};
pub use schematic::{SchematicError, SchematicWorld};
pub use versioned_dimension::VersionedDimension;
