// SPDX-License-Identifier: GPL-3.0-only

//! Execute [`ClickAction`]s: send_server, open_menu, message, custom plugin message.

use hollow_data::ClickAction;
use hollow_protocol::registry::Version;
use hollow_text::Component;

use crate::connection::ClientConnection;
use crate::packets::play::chat_message::{PacketChatMessage, PositionLegacy};
use crate::packets::play::plugin_message::PacketPluginMessage;
use crate::placeholders::Placeholders;

pub const BUNGEE_CHANNEL_LEGACY: &str = "BungeeCord";
pub const BUNGEE_CHANNEL: &str = "bungeecord:main";
pub const CUSTOM_CHANNEL: &str = "hollow:action";

/// Build the BungeeCord `Connect` payload (`UTF` strings, unsigned-short length).
pub fn bungee_connect_payload(server: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, "Connect");
    write_java_utf(&mut out, server);
    out
}

/// Custom-action payload: action name + optional extra, both Java UTF.
pub fn custom_action_payload(name: &str, extra: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, name);
    if !extra.is_empty() {
        write_java_utf(&mut out, extra);
    }
    out
}

fn write_java_utf(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..len as usize]);
}

pub fn bungee_channel(version: Version) -> &'static str {
    if version.more_or_equal(Version::V1_13) {
        BUNGEE_CHANNEL
    } else {
        BUNGEE_CHANNEL_LEGACY
    }
}

pub fn execute(conn: &ClientConnection, action: &ClickAction, ph: &Placeholders) {
    match action {
        ClickAction::None => {}
        ClickAction::Close => crate::play::world::menu::close(conn),
        ClickAction::Message { text } => {
            let parsed = hollow_text::parse(&ph.apply(text));
            send_chat(conn, parsed, PositionLegacy::Chat);
        }
        ClickAction::SendServer { server } => {
            let payload = bungee_connect_payload(&ph.apply(server));
            conn.send_packet(&PacketPluginMessage {
                channel: bungee_channel(conn.version()).to_string(),
                data: payload,
            });
        }
        ClickAction::OpenMenu { menu } => {
            crate::play::world::menu::open(conn, menu, ph);
        }
        ClickAction::Custom {
            name,
            channel,
            data,
        } => {
            let ch = channel
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(CUSTOM_CHANNEL);
            let extra = data.as_deref().unwrap_or("");
            let payload = custom_action_payload(&ph.apply(name), &ph.apply(extra));
            conn.send_packet(&PacketPluginMessage {
                channel: ch.to_string(),
                data: payload,
            });
        }
    }
}

pub fn send_chat(conn: &ClientConnection, message: Component, position: PositionLegacy) {
    conn.send_packet(&PacketChatMessage {
        message,
        position,
        sender: uuid::Uuid::nil(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_payload_is_java_utf() {
        let p = bungee_connect_payload("lobby");
        assert_eq!(&p[0..2], &[0, 7]); // "Connect"
        assert_eq!(&p[2..9], b"Connect");
        assert_eq!(&p[9..11], &[0, 5]);
        assert_eq!(&p[11..], b"lobby");
    }

    #[test]
    fn custom_payload_includes_name() {
        let p = custom_action_payload("warp", "a");
        assert!(p.windows(4).any(|w| w == b"warp"));
    }
}
