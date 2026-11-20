// SPDX-License-Identifier: GPL-3.0-only

//! Declare Commands packet (1.13+).

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

use super::transfer::TRANSFER_MIN_VERSION;

const ROOT: u8 = 0;
const LITERAL: u8 = 1;
const ARGUMENT: u8 = 2;
const EXECUTABLE: u8 = 0x04;

#[derive(Clone, Debug, Default)]
pub struct PacketDeclareCommands {
    pub commands: Vec<String>,
    pub float_command: Option<FloatCommand>,
    pub transfer_command: Option<String>,
}

#[derive(Clone, Debug)]
pub struct FloatCommand {
    pub name: String,
    pub argument: &'static str,
    pub min: f32,
    pub max: f32,
}

impl PacketOut for PacketDeclareCommands {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        const HAS_MIN_AND_MAX: u8 = 0x03;
        const BRIGADIER_FLOAT_ID: i32 = 1;
        const BRIGADIER_STRING_ID: i32 = 5;
        const GREEDY_PHRASE: i32 = 2;

        let transfer = self
            .transfer_command
            .as_deref()
            .filter(|_| version.more_or_equal(TRANSFER_MIN_VERSION));
        let argument_count =
            i32::from(self.float_command.is_some()) + i32::from(transfer.is_some());
        let children = self.commands.len() as i32 + argument_count;
        buf.write_var_int(1 + children + argument_count);

        buf.write_u8(ROOT);
        buf.write_var_int(children);
        for i in 1..=children {
            buf.write_var_int(i);
        }

        for cmd in &self.commands {
            buf.write_u8(LITERAL | EXECUTABLE);
            buf.write_var_int(0);
            buf.write_string(cmd);
        }

        if let Some(command) = &self.float_command {
            write_literal_with_argument(buf, LITERAL | EXECUTABLE, &command.name, children + 1);
        }
        if let Some(name) = transfer {
            write_literal_with_argument(buf, LITERAL, name, children + argument_count);
        }

        if let Some(command) = &self.float_command {
            write_argument(buf, command.argument);
            if version.more_or_equal(Version::V1_19) {
                buf.write_var_int(BRIGADIER_FLOAT_ID);
            } else {
                buf.write_string("brigadier:float");
            }
            buf.write_u8(HAS_MIN_AND_MAX);
            buf.write_f32(command.min);
            buf.write_f32(command.max);
        }
        if transfer.is_some() {
            // Greedy text allows a bare IPv6 address and the optional second
            // token. The command handler validates the two fields individually.
            write_argument(buf, "host");
            buf.write_var_int(BRIGADIER_STRING_ID);
            buf.write_var_int(GREEDY_PHRASE);
        }

        buf.write_var_int(0);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::DeclareCommands
    }
}

fn write_literal_with_argument(buf: &mut ByteMessage, flags: u8, name: &str, index: i32) {
    buf.write_u8(flags);
    buf.write_var_int(1);
    buf.write_var_int(index);
    buf.write_string(name);
}

fn write_argument(buf: &mut ByteMessage, name: &str) {
    buf.write_u8(ARGUMENT | EXECUTABLE);
    buf.write_var_int(0);
    buf.write_string(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_float_node_uses_the_versioned_brigadier_parser() {
        let packet = PacketDeclareCommands {
            commands: vec!["fly".into()],
            float_command: Some(FloatCommand {
                name: "speed".into(),
                argument: "value",
                min: 0.0,
                max: 1.0,
            }),
            transfer_command: None,
        };
        for (version, parser) in [
            (Version::V1_18_2, b"\x0Fbrigadier:float".as_slice()),
            (Version::V1_19, b"\x01".as_slice()),
        ] {
            let mut wire = ByteMessage::new();
            packet.encode(&mut wire, version);
            let expected = [
                // Root pointing to two literals, second literal pointing to a float node.
                b"\x04\x00\x02\x01\x02\x05\x00\x03fly\x05\x01\x03\x05speed\x06\x00\x05value"
                    .as_slice(),
                parser,
                // Two bound flags, BE floats 0 and 1, root index.
                b"\x03\x00\x00\x00\x00\x3F\x80\x00\x00\x00".as_slice(),
            ]
            .concat();
            assert_eq!(wire.as_read_slice(), expected, "{version:?}");
        }
    }

    #[test]
    fn transfer_node_is_only_advertised_to_clients_that_support_transfer() {
        let packet = PacketDeclareCommands {
            transfer_command: Some("go".into()),
            ..PacketDeclareCommands::default()
        };
        let mut old = ByteMessage::new();
        packet.encode(&mut old, Version::V1_20_3);
        assert_eq!(old.as_read_slice(), b"\x01\x00\x00\x00");

        let mut current = ByteMessage::new();
        packet.encode(&mut current, Version::V1_20_5);
        assert_eq!(
            current.as_read_slice(),
            b"\x03\x00\x01\x01\x01\x01\x02\x02go\x06\x00\x04host\x05\x02\x00"
        );
    }
}
