// SPDX-License-Identifier: GPL-3.0-only

//! Dimension types and the embedded per-version codec/tags registry.

pub mod dimension;
pub mod dimension_registry;
pub mod dimension_type;
pub mod versioned_dimension;

pub use dimension::Dimension;
pub use dimension_registry::DimensionRegistry;
pub use dimension_type::DimensionType;
pub use versioned_dimension::VersionedDimension;
