// SPDX-License-Identifier: GPL-3.0-only

/// An action fired by an NPC click or a menu slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClickAction {
    /// Send the player to another backend through the BungeeCord plugin channel.
    SendServer { server: String },
    /// Open a configured chest menu.
    OpenMenu { menu: String },
    /// Chat / action-bar message (MiniMessage, placeholders expanded).
    Message { text: String },
    /// Close the open menu.
    Close,
    /// Plugin message on `hollow:action` (or a custom channel) for the proxy.
    Custom {
        name: String,
        channel: Option<String>,
        data: Option<String>,
    },
    /// No-op.
    None,
}

impl ClickAction {
    pub fn is_none(&self) -> bool {
        matches!(self, ClickAction::None)
    }
}

#[cfg(test)]
mod tests {
    use super::ClickAction;

    #[test]
    fn none_predicate() {
        assert!(ClickAction::None.is_none());
        assert!(!ClickAction::Close.is_none());
    }
}
