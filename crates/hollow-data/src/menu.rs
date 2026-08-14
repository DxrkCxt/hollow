// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use crate::action::ClickAction;

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub material: String,
    pub name: String,
    pub lore: Vec<String>,
    pub amount: i32,
    pub on_click: ClickAction,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub id: String,
    pub title: String,
    pub size: i32,
    pub items: HashMap<i16, MenuItem>,
}

impl Menu {
    pub fn rows(&self) -> i32 {
        (self.size.max(9) / 9).clamp(1, 6)
    }
}
