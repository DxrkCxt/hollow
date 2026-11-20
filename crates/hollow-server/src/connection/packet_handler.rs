// SPDX-License-Identifier: GPL-3.0-only

use std::net::SocketAddr;
use std::sync::atomic::Ordering;

use base64::prelude::*;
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

fn random_positive_int() -> i32 {
    (Uuid::new_v4().as_u128() as i32) & i32::MAX
}

/// Handle a packet and indicate whether the client is ready to enter Play.
pub fn handle(conn: &ClientConnection, inbound: Inbound) -> bool {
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
        Inbound::LoginStart { username, .. } => return handle_login_start(conn, username),
        Inbound::LoginPluginResponse {
            message_id,
            success,
            data,
        } => return handle_login_plugin_response(conn, message_id, success, data),
        Inbound::LoginAcknowledged => {
            if conn.shared.encode_state() != State::Configuration {
                conn.shared.close();
                return false;
            }
            conn.on_login_acknowledged_received();
        }
        Inbound::FinishConfiguration => {
            if !conn.shared.configuration_sent.load(Ordering::Relaxed) {
                conn.shared.close();
                return false;
            }
            return true;
        }
        Inbound::KnownPacks { packs } => {
            if conn.shared.configuration_in_progress() {
                conn.on_known_packs_received(&packs);
            }
        }
        Inbound::ChatCommand { command } => crate::play::on_command(conn, &command),
        Inbound::ChatMessage { message } => crate::play::on_chat(conn, &message),
        Inbound::KeepAlive { id } => conn.on_keep_alive_received(id),
        Inbound::PluginMessage { channel, data } => {
            crate::play::on_plugin_message(conn, &channel, &data)
        }
        Inbound::InteractEntity { entity_id, .. } => crate::play::on_interact(conn, entity_id),
        Inbound::ClickWindow { window_id, slot } => {
            crate::play::on_click_window(conn, window_id, slot)
        }
        Inbound::ChangeWindowSlots {
            window_id,
            slot,
            action,
        } => crate::play::on_change_window_slots(conn, window_id, slot, action),
        Inbound::CloseWindow { window_id } => crate::play::on_close_window(conn, window_id),
        Inbound::PlayerMove {
            x,
            y,
            z,
            yaw,
            pitch,
        } => crate::play::on_move(conn, x, y, z, yaw, pitch),
        Inbound::PlayerLook { yaw, pitch } => crate::play::on_look(conn, yaw, pitch),
        Inbound::UseItem => crate::play::on_use_item(conn),
        Inbound::HeldItem { slot } => crate::play::on_held_item(conn, slot),
        Inbound::PlayerDig { status } => crate::play::on_dig(conn, status),
        Inbound::PickItemFromBlock { x, y, z } => {
            crate::play::world::pick_item::handle(conn, x, y, z)
        }
    }
    false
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
        }
        HandshakeIntent::Login | HandshakeIntent::Transfer => {
            conn.update_state(State::Login);
            if intent == HandshakeIntent::Transfer && !config.accept_transfers {
                conn.disconnect(red_text("This server does not accept transfers"));
                return;
            }

            if !conn.version().is_supported() {
                if config.allow_unsupported_versions {
                    conn.update_version(Version::max());
                } else {
                    conn.disconnect(red_text("Unsupported client version"));
                    return;
                }
            }

            let socket_peer = host
                .contains("^Floodgate^")
                .then(|| {
                    conn.shared
                        .address
                        .lock()
                        .unwrap()
                        .parse::<SocketAddr>()
                        .map(|addr| addr.ip())
                        .ok()
                })
                .flatten();
            let (host, floodgate) = match forwarding::floodgate_handshake(
                config.floodgate.as_ref(),
                socket_peer,
                &host,
            ) {
                Ok(value) => value,
                Err(_) => {
                    conn.disconnect(red_text("Can't verify Floodgate player info"));
                    return;
                }
            };
            if floodgate
                .as_ref()
                .is_some_and(|data| data.from_proxy == config.info_forwarding.is_none())
            {
                conn.disconnect(red_text(
                    "Floodgate transport does not match the server forwarding mode",
                ));
                return;
            }

            if config.info_forwarding.is_legacy() {
                let mut split = host.split('\0').skip(1);
                if let (Some(address), Some(uuid)) = (split.next(), split.next())
                    && let Some(uuid) = uuid_util::from_string(uuid)
                {
                    let properties = split.next();
                    if split.next().is_some() {
                        conn.disconnect(red_text("Invalid BungeeCord handshake format"));
                        return;
                    }
                    conn.set_address(address.to_string());
                    let mut profile = conn.shared.game_profile.lock().unwrap();
                    profile.uuid = Some(uuid);
                    if let Some(json) = properties {
                        profile.properties = forwarding::properties_from_bungee_json(json);
                    }
                } else {
                    conn.disconnect(red_text(
                        "You've enabled player info forwarding. You need to connect with proxy",
                    ));
                    return;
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
                        return;
                    }
                }
            }

            if let Some(identity) = floodgate {
                if conn.shared.uuid().is_some_and(|uuid| uuid != identity.uuid) {
                    conn.disconnect(red_text(
                        "Forwarded player identity does not match Floodgate",
                    ));
                    return;
                }
                conn.set_address(identity.address.to_string());
                let mut profile = conn.shared.game_profile.lock().unwrap();
                profile.uuid = Some(identity.uuid);
                profile.username = Some(identity.username);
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
            .map(|png| format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png))),
    };
    conn.send_packet(&response);
}

pub(super) fn handle_login_start(conn: &ClientConnection, username: String) -> bool {
    if conn.shared.encode_state() != State::Login {
        conn.shared.close();
        return false;
    }
    log::trace_join(|| format!("login_start user={username} ver={:?}", conn.version()));
    let config = &conn.server.config;

    if config.max_players > 0 && conn.server.connections.count() as i32 >= config.max_players {
        conn.disconnect(red_text("Too many players connected"));
        return false;
    }

    if config.info_forwarding.is_modern() {
        if *conn.shared.velocity_login_message_id.lock().unwrap() != -1 {
            conn.shared.close();
            return false;
        }
        let login_id = random_positive_int();
        let request = PacketLoginPluginRequest {
            message_id: login_id,
            channel: constants::VELOCITY_INFO_CHANNEL.to_string(),
            data: vec![forwarding::VELOCITY_MAX_SUPPORTED_FORWARDING_VERSION],
        };
        *conn.shared.velocity_login_message_id.lock().unwrap() = login_id;
        conn.send_packet(&request);
        return false;
    }

    {
        let mut profile = conn.shared.game_profile.lock().unwrap();
        profile
            .uuid
            .get_or_insert_with(|| uuid_util::offline_mode_uuid(&username));
        profile.username.get_or_insert(username);
    }
    conn.fire_login_success()
}

fn handle_login_plugin_response(
    conn: &ClientConnection,
    message_id: i32,
    success: bool,
    data: Option<Vec<u8>>,
) -> bool {
    let config = &conn.server.config;
    if !config.info_forwarding.is_modern() || conn.shared.encode_state() != State::Login {
        return false;
    }
    {
        let mut pending = conn.shared.velocity_login_message_id.lock().unwrap();
        if *pending == -1 || *pending != message_id {
            return false;
        }
        *pending = -1;
    }

    let data = match (success, data) {
        (true, Some(d)) => d,
        _ => {
            conn.disconnect(red_text("You need to connect with Velocity"));
            return false;
        }
    };

    let mut msg = ByteMessage::from_bytes(&data);
    if !forwarding::check_velocity_key_integrity(&config.info_forwarding.secret_key, &mut msg) {
        conn.disconnect(red_text("Can't verify forwarded player info"));
        return false;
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
            return false;
        }
    };

    let max = forwarding::VELOCITY_MAX_SUPPORTED_FORWARDING_VERSION as i32;
    if !(1..=max).contains(&fwd_version) {
        conn.disconnect(red_text(&format!(
            "Unsupported forwarding version {fwd_version}, wanted upto {max}"
        )));
        return false;
    }

    if conn.shared.uuid().is_some_and(|expected| expected != uuid) {
        conn.disconnect(red_text(
            "Forwarded player identity does not match Floodgate",
        ));
        return false;
    }

    conn.set_address(address);
    {
        let mut profile = conn.shared.game_profile.lock().unwrap();
        profile.uuid = Some(uuid);
        profile.username = Some(username);
        profile.properties = properties;
    }
    conn.fire_login_success()
}
