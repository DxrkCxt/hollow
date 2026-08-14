// SPDX-License-Identifier: GPL-3.0-only

use uuid::Uuid;

use crate::constants;
use crate::forwarding;
use crate::packets::login::plugin_request::PacketLoginPluginRequest;
use crate::packets::status::ping::PacketStatusPing;
use crate::packets::status::response::PacketStatusResponse;
use crate::server::log;
use hollow_protocol::ByteMessage;
use hollow_protocol::packet::{HandshakeIntent, Inbound};
use hollow_protocol::registry::{State, Version};
use hollow_protocol::uuid_util;

use super::client_connection::{ClientConnection, red_text};

fn encode_base64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i];
        let b1 = if i + 1 < data.len() { data[i + 1] } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] } else { 0 };
        let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | b2 as u32;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if i + 1 < data.len() {
            out.push(T[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < data.len() {
            out.push(T[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn random_positive_int() -> i32 {
    (Uuid::new_v4().as_u128() as i32) & i32::MAX
}

pub fn handle(conn: &ClientConnection, inbound: Inbound) {
    match inbound {
        Inbound::Handshake {
            version,
            host,
            port: _,
            intent,
        } => handle_handshake(conn, version, host, intent),
        Inbound::StatusRequest => handle_status_request(conn),
        Inbound::StatusPing { payload } => {
            conn.shared
                .send_packet_and_close(&PacketStatusPing { payload });
        }
        Inbound::LoginStart { username, uuid } => handle_login_start(conn, username, uuid),
        Inbound::LoginPluginResponse {
            message_id,
            success,
            data,
        } => handle_login_plugin_response(conn, message_id, success, data),
        Inbound::LoginAcknowledged => conn.on_login_acknowledged_received(),
        Inbound::FinishConfiguration => conn.spawn_player(),
        Inbound::KnownPacks => conn.on_known_packs_received(),
        Inbound::KeepAlive { id } => handle_keep_alive(conn, id),
        Inbound::PluginMessage { .. } => {}
        Inbound::InteractEntity { entity_id, .. } => {
            let ph = conn.placeholders();
            crate::interact::npc::handle_click(conn, entity_id, &ph);
            crate::interact::hologram::handle_click(conn, entity_id, &ph);
        }
        Inbound::ClickWindow { window_id, slot } => {
            crate::interact::menu::handle_click(conn, window_id, slot, &conn.placeholders());
        }
        Inbound::CloseWindow { window_id } => {
            crate::interact::menu::handle_close(conn, window_id);
        }
        Inbound::PlayerMove { y } => handle_move(conn, y),
    }
}

fn handle_keep_alive(conn: &ClientConnection, id: i64) {
    use std::sync::atomic::Ordering;
    if id == conn.shared.last_keep_alive_id.load(Ordering::Relaxed) {
        let sent = conn.shared.last_keep_alive_sent_ms.load(Ordering::Relaxed);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let ping = (now - sent).clamp(0, 60_000) as i32;
        conn.shared.ping_ms.store(ping, Ordering::Relaxed);
    }
}

fn handle_move(conn: &ClientConnection, y: f64) {
    let c = &conn.server.config;
    if c.void_teleport && y < c.min_y {
        conn.teleport_to_spawn();
        let raw = hollow_text::minimessage::serialize(&c.void_message);
        if !raw.is_empty() {
            let msg = hollow_text::parse(&conn.placeholders().apply(&raw));
            crate::actions::send_chat(
                conn,
                msg,
                crate::packets::play::chat_message::PositionLegacy::Chat,
            );
        }
    }
}

fn handle_handshake(
    conn: &ClientConnection,
    version: Version,
    host: String,
    intent: HandshakeIntent,
) {
    conn.update_version(version);
    let config = &conn.server.config;

    match intent {
        HandshakeIntent::Status => {
            conn.update_state(State::Status);
            log::debug(format!(
                "Pinged from {} [{:?}]",
                conn.shared.address(),
                conn.version()
            ));
        }
        HandshakeIntent::Login | HandshakeIntent::Transfer => {
            conn.update_state(State::Login);

            if !conn.version().is_supported() {
                conn.disconnect(red_text("Unsupported client version"));
                return;
            }

            if config.info_forwarding.is_legacy() {
                let split: Vec<&str> = host.split('\0').collect();
                if split.len() == 3 || split.len() == 4 {
                    conn.set_address(split[1].to_string());
                    let mut profile = conn.shared.game_profile.lock().unwrap();
                    profile.uuid = uuid_util::from_string(split[2]);
                    if split.len() == 4 {
                        profile.properties = forwarding::properties_from_bungee_json(split[3]);
                    }
                } else {
                    conn.disconnect(red_text(
                        "You've enabled player info forwarding. You need to connect with proxy",
                    ));
                }
            } else if config.info_forwarding.is_bungee_guard() {
                match forwarding::check_bungee_guard_handshake(&host, &config.info_forwarding) {
                    Some((addr, uuid)) => {
                        conn.set_address(addr);
                        let mut profile = conn.shared.game_profile.lock().unwrap();
                        profile.uuid = Some(uuid);
                        if let Some(json) = host.split('\0').nth(3) {
                            profile.properties = forwarding::properties_from_bungee_json(json);
                        }
                    }
                    None => {
                        conn.disconnect(red_text("Invalid BungeeGuard token or handshake format"));
                    }
                }
            }
        }
        HandshakeIntent::Unknown => conn.disconnect(red_text("Invalid handshake intent!")),
    }
}

fn handle_status_request(conn: &ClientConnection) {
    let config = &conn.server.config;
    let static_protocol = config.ping_data.protocol;

    let protocol = if static_protocol > 0 {
        static_protocol
    } else if config.info_forwarding.is_none() {
        conn.version().protocol_number()
    } else {
        Version::max().protocol_number()
    };

    let response = PacketStatusResponse {
        version_name: hollow_text::legacy::serialize_section(&config.ping_data.version),
        protocol,
        max_players: config.max_players,
        online_players: conn.server.connections.count() as i32,
        description: config.ping_data.description.clone(),
        sample: Vec::new(),
        favicon: conn
            .server
            .config
            .favicon_png
            .as_ref()
            .map(|png| format!("data:image/png;base64,{}", encode_base64(png))),
    };
    conn.send_packet(&response);
}

fn handle_login_start(conn: &ClientConnection, username: String, _uuid: Option<Uuid>) {
    let config = &conn.server.config;

    if config.max_players > 0 && conn.server.connections.count() as i32 >= config.max_players {
        conn.disconnect(red_text("Too many players connected"));
        return;
    }

    if config.info_forwarding.is_modern() {
        let login_id = random_positive_int();
        let mut msg = ByteMessage::new();
        msg.write_u8(forwarding::VELOCITY_MAX_SUPPORTED_FORWARDING_VERSION);
        let request = PacketLoginPluginRequest {
            message_id: login_id,
            channel: constants::VELOCITY_INFO_CHANNEL.to_string(),
            data: msg.to_byte_array(),
        };
        *conn.shared.velocity_login_message_id.lock().unwrap() = login_id;
        conn.send_packet(&request);
        return;
    }

    {
        let mut profile = conn.shared.game_profile.lock().unwrap();
        profile.username = Some(username.clone());
        profile.uuid = Some(uuid_util::offline_mode_uuid(&username));
    }
    conn.fire_login_success();
}

fn handle_login_plugin_response(
    conn: &ClientConnection,
    message_id: i32,
    success: bool,
    data: Option<Vec<u8>>,
) {
    let config = &conn.server.config;
    if !(config.info_forwarding.is_modern()
        && message_id == *conn.shared.velocity_login_message_id.lock().unwrap())
    {
        return;
    }

    let data = match (success, data) {
        (true, Some(d)) => d,
        _ => {
            conn.disconnect(red_text("You need to connect with Velocity"));
            return;
        }
    };

    let mut msg = ByteMessage::from_bytes(&data);
    if !forwarding::check_velocity_key_integrity(&config.info_forwarding.secret_key, &mut msg) {
        conn.disconnect(red_text("Can't verify forwarded player info"));
        return;
    }

    let result = (|| -> hollow_protocol::DecodeResult<(
        i32,
        String,
        Uuid,
        String,
        Vec<hollow_data::ProfileProperty>,
    )> {
        let version = msg.read_var_int()?;
        let address = msg.read_string()?;
        let uuid = msg.read_uuid()?;
        let username = msg.read_string()?;
        let mut properties = Vec::new();
        if msg.readable_bytes() > 0 {
            let n = msg.read_var_int().unwrap_or(0);
            for _ in 0..n.max(0) {
                let name = msg.read_string()?;
                let value = msg.read_string()?;
                let signature = if msg.read_bool()? {
                    Some(msg.read_string()?)
                } else {
                    None
                };
                properties.push(hollow_data::ProfileProperty::new(name, value, signature));
            }
        }
        Ok((version, address, uuid, username, properties))
    })();

    let (fwd_version, address, uuid, username, properties) = match result {
        Ok(v) => v,
        Err(_) => {
            conn.disconnect(red_text("Can't verify forwarded player info"));
            return;
        }
    };

    let max = forwarding::VELOCITY_MAX_SUPPORTED_FORWARDING_VERSION as i32;
    if fwd_version > max {
        conn.disconnect(red_text(&format!(
            "Unsupported forwarding version {fwd_version}, wanted upto {max}"
        )));
        return;
    }

    conn.set_address(address);
    {
        let mut profile = conn.shared.game_profile.lock().unwrap();
        profile.uuid = Some(uuid);
        profile.username = Some(username);
        profile.properties = properties;
    }
    conn.fire_login_success();
}
