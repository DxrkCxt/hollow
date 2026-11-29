// SPDX-License-Identifier: GPL-3.0-only

//! Packet contracts shared by the whole protocol layer.
//!
//! Outbound packets implement `PacketOut`. Inbound packets are decoded into the
//! data-carrying `Inbound` enum (so the handler is decoupled from packet structs);
//! `decode_inbound` is implemented in `protocol::packets`.

use uuid::Uuid;

use crate::ByteMessage;
use crate::registry::{PacketKind, Version};

/// One entry of the configuration Known Packs packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownPack {
    pub namespace: String,
    pub id: String,
    pub version: String,
}

/// An outbound packet. `encode` writes only the packet body (the id is written by
/// the encoder via `kind`).
pub trait PacketOut: Send + Sync {
    fn encode(&self, buf: &mut ByteMessage, version: Version);
    fn kind(&self) -> PacketKind;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandshakeIntent {
    Status,
    Login,
    Transfer,
    Unknown,
}

impl HandshakeIntent {
    pub fn of(value: i32) -> HandshakeIntent {
        match value {
            1 => HandshakeIntent::Status,
            2 => HandshakeIntent::Login,
            3 => HandshakeIntent::Transfer,
            _ => HandshakeIntent::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSlotAction {
    CrossSlot,
    Swap(i16),
    Drop,
}

/// Decoded inbound packets, carrying only what the handler needs.
#[derive(Clone, Debug)]
pub enum Inbound {
    Handshake {
        version: Version,
        host: String,
        port: u16,
        intent: HandshakeIntent,
    },
    StatusRequest,
    StatusPing {
        payload: i64,
    },
    LoginStart {
        username: String,
        uuid: Option<Uuid>,
    },
    LoginPluginResponse {
        message_id: i32,
        success: bool,
        data: Option<Vec<u8>>,
    },
    LoginAcknowledged,
    FinishConfiguration,
    KnownPacks {
        packs: Vec<KnownPack>,
    },
    ChatCommand {
        command: String,
    },
    ChatMessage {
        message: String,
    },
    /// Inbound keep-alive (configuration or play); content is ignored by the handler.
    KeepAlive {
        id: i64,
    },
    /// Inbound plugin message (configuration); ignored by the handler.
    PluginMessage {
        channel: String,
        data: Vec<u8>,
    },
    InteractEntity {
        entity_id: i32,
        sneak: bool,
        primary: bool,
    },
    ClickWindow {
        window_id: i32,
        slot: i16,
    },
    ChangeWindowSlots {
        window_id: i32,
        slot: i16,
        action: WindowSlotAction,
    },
    CloseWindow {
        window_id: i32,
    },
    PlayerMove {
        x: f64,
        y: f64,
        z: f64,
        yaw: Option<f32>,
        pitch: Option<f32>,
    },
    PlayerLook {
        yaw: f32,
        pitch: f32,
    },
    UseItem,
    PickItemFromBlock {
        x: i32,
        y: i32,
        z: i32,
    },
    HeldItem {
        slot: i32,
    },
    PlayerDig {
        status: i32,
    },
    PlayerAbilities {
        flying: bool,
    },
}
