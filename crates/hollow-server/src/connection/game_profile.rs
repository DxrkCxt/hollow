// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::Arc;

use uuid::Uuid;

use hollow_data::ProfileProperty;

#[derive(Clone, Debug, Default)]
pub struct GameProfile {
    pub uuid: Option<Uuid>,
    pub username: Option<String>,
    pub properties: Vec<ProfileProperty>,
    pub prefix: String,
    pub suffix: String,
    pub group: String,
    pub weight: i32,
    pub extras: HashMap<String, String>,
    pub tab_name: Option<Arc<hollow_text::Component>>,
}
