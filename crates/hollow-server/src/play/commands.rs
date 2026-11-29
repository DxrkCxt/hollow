// SPDX-License-Identifier: GPL-3.0-only

//! In-game commands and their configured aliases.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::num::NonZeroU16;
use std::str::SplitWhitespace;
use std::sync::atomic::Ordering;

use crate::configuration::HollowConfig;
use crate::connection::ClientConnection;
use crate::packets::play::chat_message::PositionLegacy;
use crate::packets::play::declare_commands::{FloatCommand, PacketDeclareCommands};
use crate::packets::play::player_abilities::PacketPlayerAbilities;
use crate::packets::play::transfer::{PacketTransfer, TRANSFER_MIN_VERSION};
use crate::play::actions::send_chat;

const MIN_FLY_SPEED: f32 = 0.0;
const MAX_FLY_SPEED: f32 = 1.0;
const DEFAULT_TRANSFER_PORT: NonZeroU16 = NonZeroU16::new(25_565).unwrap();

pub fn handle(conn: &ClientConnection, raw: &str) {
    let mut args = raw.trim().trim_start_matches('/').split_whitespace();
    let Some(name) = args.next() else {
        return;
    };
    let cfg = &conn.server.config;
    if alias_matches(&cfg.cmd_spawn, name) {
        conn.teleport_to_spawn();
        return;
    }
    if alias_matches(&cfg.cmd_fly, name) {
        toggle_fly(conn);
        return;
    }
    if alias_matches(&cfg.cmd_fly_speed, name) {
        if let Some(speed) = parse_fly_speed(args, cfg.player.flying_speed) {
            conn.shared
                .flying_speed
                .store(speed.to_bits(), Ordering::Relaxed);
            send_flight_abilities(conn);
        } else {
            send_chat(
                conn,
                hollow_text::Component::text("Flight speed must be a number from 0.0 to 1.0."),
                PositionLegacy::Chat,
            );
        }
        return;
    }
    if cfg.scoreboard.enable && alias_matches(&cfg.scoreboard.toggle_command, name) {
        let visible = crate::play::scoreboard::toggle(conn);
        let msg = if visible {
            "<gray>Scoreboard <green>shown"
        } else {
            "<gray>Scoreboard <red>hidden"
        };
        send_chat(conn, hollow_text::parse(msg), PositionLegacy::Chat);
        return;
    }
    if alias_matches(&cfg.cmd_transfer, name) {
        handle_transfer(conn, args);
    }
}

fn alias_matches(configured: &str, got: &str) -> bool {
    let alias = configured.trim().trim_start_matches('/');
    !alias.is_empty() && alias.eq_ignore_ascii_case(got)
}

fn toggle_fly(conn: &ClientConnection) {
    let was_flying = conn.shared.flying.fetch_xor(true, Ordering::Relaxed);
    let now_flying = !was_flying;
    conn.shared.can_fly.store(now_flying, Ordering::Relaxed);
    send_flight_abilities(conn);
}

fn parse_fly_speed(mut args: SplitWhitespace<'_>, default: f32) -> Option<f32> {
    let Some(speed) = args.next() else {
        return Some(default);
    };
    let speed = speed.parse::<f32>().ok()?;
    (args.next().is_none() && (MIN_FLY_SPEED..=MAX_FLY_SPEED).contains(&speed)).then_some(speed)
}

fn send_flight_abilities(conn: &ClientConnection) {
    conn.send_packet(&PacketPlayerAbilities {
        invincible: false,
        can_fly: conn.shared.can_fly.load(Ordering::Relaxed),
        flying: conn.shared.flying.load(Ordering::Relaxed),
        creative: conn.server.config.player.game_mode == 1,
        flying_speed: f32::from_bits(conn.shared.flying_speed.load(Ordering::Relaxed)),
        field_of_view: 0.1,
    });
}

fn handle_transfer(conn: &ClientConnection, args: SplitWhitespace<'_>) {
    let error = if conn.version().less(TRANSFER_MIN_VERSION) {
        "Transferring to another server requires Minecraft 1.20.5 or later."
    } else if let Some(packet) = parse_transfer(args) {
        conn.send_packet(&packet);
        return;
    } else {
        "Enter a hostname or IP address and an optional port from 1 to 65535."
    };
    send_chat(
        conn,
        hollow_text::Component::text(error),
        PositionLegacy::Chat,
    );
}

fn parse_transfer(mut args: SplitWhitespace<'_>) -> Option<PacketTransfer<'_>> {
    let host = transfer_host(args.next()?)?;
    let port = args
        .next()
        .map_or(Some(DEFAULT_TRANSFER_PORT), |port| port.parse().ok())?;
    args.next()
        .is_none()
        .then_some(PacketTransfer { host, port })
}

fn transfer_host(raw: &str) -> Option<&str> {
    if raw.contains(':') {
        let address = raw
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(raw);
        return address.parse::<Ipv6Addr>().is_ok().then_some(address);
    }

    let name = raw.strip_suffix('.').unwrap_or(raw);
    if name.contains('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return (!raw.ends_with('.') && name.parse::<Ipv4Addr>().is_ok()).then_some(raw);
    }

    (name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        }))
    .then_some(raw)
}

pub(crate) fn declare_packet(config: &HollowConfig) -> PacketDeclareCommands {
    let name = config.cmd_fly_speed.trim().trim_start_matches('/');
    let float_command = (!name.is_empty()).then(|| FloatCommand {
        name: name.to_owned(),
        argument: "speed",
        min: MIN_FLY_SPEED,
        max: MAX_FLY_SPEED,
    });
    let transfer = config.cmd_transfer.trim().trim_start_matches('/');
    PacketDeclareCommands {
        commands: declared(config),
        float_command,
        transfer_command: (!transfer.is_empty()).then(|| transfer.to_owned()),
    }
}

pub fn declared(config: &HollowConfig) -> Vec<String> {
    let mut out = Vec::new();
    let spawn = config.cmd_spawn.trim().trim_start_matches('/');
    if !spawn.is_empty() {
        out.push(spawn.to_string());
    }
    let fly = config.cmd_fly.trim().trim_start_matches('/');
    if !fly.is_empty() {
        out.push(fly.to_string());
    }
    let toggle = config
        .scoreboard
        .toggle_command
        .trim()
        .trim_start_matches('/');
    if config.scoreboard.enable && !toggle.is_empty() {
        out.push(toggle.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{alias_matches, parse_fly_speed, parse_transfer};

    #[test]
    fn empty_alias_disables() {
        assert!(!alias_matches("", "spawn"));
        assert!(alias_matches("home", "HOME"));
    }

    #[test]
    fn fly_speed_accepts_the_inclusive_range_and_resets_without_an_argument() {
        assert_eq!(parse_fly_speed("".split_whitespace(), 0.05), Some(0.05));
        for (arg, expected) in [("0", 0.0), ("0.25", 0.25), ("1", 1.0)] {
            assert_eq!(
                parse_fly_speed(arg.split_whitespace(), 0.05),
                Some(expected)
            );
        }
    }

    #[test]
    fn fly_speed_rejects_out_of_range_or_extra_arguments() {
        for args in ["-0.01", "1.01", "NaN", "inf", "fast", "0.5 extra"] {
            assert_eq!(parse_fly_speed(args.split_whitespace(), 0.05), None);
        }
    }

    #[test]
    fn transfer_accepts_hostnames_and_ip_addresses_with_an_optional_port() {
        let cases = [
            ("example.org", "example.org", 25_565),
            ("example.org. 1", "example.org.", 1),
            ("127.0.0.1 65535", "127.0.0.1", 65_535),
            ("2001:db8::1", "2001:db8::1", 25_565),
            ("[2001:db8::1] 25570", "2001:db8::1", 25_570),
        ];
        for (args, host, port) in cases {
            let packet = parse_transfer(args.split_whitespace()).unwrap();
            assert_eq!((packet.host, packet.port.get()), (host, port), "{args}");
        }
    }

    #[test]
    fn transfer_rejects_malformed_destinations_and_ports() {
        for args in [
            "",
            "https://example.org",
            "example.org:25565",
            "example..org",
            "-example.org",
            "[example.org]",
            "1.2.3.999",
            "example.org 0",
            "example.org 65536",
            "example.org -1",
            "example.org 25565 extra",
        ] {
            assert!(parse_transfer(args.split_whitespace()).is_none(), "{args}");
        }
    }
}
