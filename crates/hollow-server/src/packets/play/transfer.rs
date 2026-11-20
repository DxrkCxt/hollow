// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU16;

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};

pub const TRANSFER_MIN_VERSION: Version = Version::V1_20_5;

pub struct PacketTransfer<'a> {
    pub host: &'a str,
    pub port: NonZeroU16,
}

impl PacketOut for PacketTransfer<'_> {
    fn encode(&self, buf: &mut ByteMessage, _version: Version) {
        buf.write_string(self.host);
        buf.write_var_int(i32::from(self.port.get()));
    }

    fn kind(&self) -> PacketKind {
        PacketKind::Transfer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_destination_as_string_then_varint() {
        let packet = PacketTransfer {
            host: "example.org",
            port: NonZeroU16::new(25_565).unwrap(),
        };
        let mut buf = ByteMessage::new();
        packet.encode(&mut buf, Version::V1_20_5);
        assert_eq!(buf.as_read_slice(), b"\x0Bexample.org\xDD\xC7\x01");
    }
}
