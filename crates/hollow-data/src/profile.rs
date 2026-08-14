// SPDX-License-Identifier: GPL-3.0-only

/// A game-profile property (typically `textures` for a skin).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

impl ProfileProperty {
    pub fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        signature: Option<String>,
    ) -> Self {
        ProfileProperty {
            name: name.into(),
            value: value.into(),
            signature,
        }
    }
}
