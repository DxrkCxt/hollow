// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::OnceLock;

use super::version::Version;

/// Identifies a packet type, used as the registry key in both directions
/// (equivalent to mapping by `Class<?>` in the Java original).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PacketKind {
    Handshake,
    StatusRequest,
    StatusResponse,
    StatusPing,
    LoginStart,
    LoginPluginResponse,
    LoginAcknowledged,
    LoginDisconnect,
    LoginSuccess,
    LoginPluginRequest,
    PluginMessage,
    Disconnect,
    FinishConfiguration,
    KeepAlive,
    KnownPacks,
    UpdateTags,
    RegistryData,
    DeclareCommands,
    /// Play "join game" packet (PacketLogin in the Java sources).
    JoinGame,
    PlayerAbilities,
    PlayerPositionAndLook,
    ChatMessage,
    BossBar,
    PlayerInfo,
    PlayerInfoRemove,
    Teams,
    ScoreboardObjective,
    DisplayScoreboard,
    UpdateScore,
    ResetScore,
    TitleLegacy,
    TitleSetTitle,
    TitleSetSubTitle,
    TitleTimes,
    PlayerListHeader,
    SpawnPosition,
    GameEvent,
    SetCenterChunk,
    ChunkData,
    UpdateLight,
    ChunkWithLight,
    WorldBorder,
    SetCompression,
    SpawnPlayer,
    SpawnEntity,
    EntityHeadLook,
    UpdateTime,
    OpenScreen,
    WindowItems,
    CloseScreen,
    InteractEntity,
    ClickWindow,
    ChatCommand,
    ChatCommandSigned,
    PlayerPosition,
    PlayerPositionLook,
    PlayerRotation,
    EntityMetadata,
    SpawnLiving,
    DestroyEntities,
    TeleportEntity,
    EntityPositionSync,
    SetSlot,
    SetPlayerInventory,
    PickItemFromBlock,
    HeldItem,
    UseItem,
    UseItemOn,
    PlayerDigging,
    Transfer,
}

impl PacketKind {
    /// Java class simple name, used for log parity (PacketUtils.toDetailedInfo).
    pub fn class_name(self) -> &'static str {
        use PacketKind::*;
        match self {
            Handshake => "PacketHandshake",
            StatusRequest => "PacketStatusRequest",
            StatusResponse => "PacketStatusResponse",
            StatusPing => "PacketStatusPing",
            LoginStart => "PacketLoginStart",
            LoginPluginResponse => "PacketLoginPluginResponse",
            LoginAcknowledged => "PacketLoginAcknowledged",
            LoginDisconnect => "PacketLoginDisconnect",
            LoginSuccess => "PacketLoginSuccess",
            LoginPluginRequest => "PacketLoginPluginRequest",
            PluginMessage => "PacketPluginMessage",
            Disconnect => "PacketDisconnect",
            FinishConfiguration => "PacketFinishConfiguration",
            KeepAlive => "PacketKeepAlive",
            KnownPacks => "PacketKnownPacks",
            UpdateTags => "PacketUpdateTags",
            RegistryData => "PacketRegistryData",
            DeclareCommands => "PacketDeclareCommands",
            JoinGame => "PacketLogin",
            PlayerAbilities => "PacketPlayerAbilities",
            PlayerPositionAndLook => "PacketPlayerPositionAndLook",
            ChatMessage => "PacketChatMessage",
            BossBar => "PacketBossBar",
            PlayerInfo => "PacketPlayerInfo",
            PlayerInfoRemove => "PacketPlayerInfoRemove",
            Teams => "PacketTeams",
            ScoreboardObjective => "PacketScoreboardObjective",
            DisplayScoreboard => "PacketDisplayScoreboard",
            UpdateScore => "PacketUpdateScore",
            ResetScore => "PacketResetScore",
            TitleLegacy => "PacketTitleLegacy",
            TitleSetTitle => "PacketTitleSetTitle",
            TitleSetSubTitle => "PacketTitleSetSubTitle",
            TitleTimes => "PacketTitleTimes",
            PlayerListHeader => "PacketPlayerListHeader",
            SpawnPosition => "PacketSpawnPosition",
            GameEvent => "PacketGameEvent",
            SetCenterChunk => "PacketSetCenterChunk",
            ChunkData => "PacketChunkData",
            UpdateLight => "PacketUpdateLight",
            ChunkWithLight => "PacketChunkWithLight",
            WorldBorder => "PacketWorldBorder",
            SetCompression => "PacketSetCompression",
            SpawnPlayer => "PacketSpawnPlayer",
            SpawnEntity => "PacketSpawnEntity",
            EntityHeadLook => "PacketEntityHeadLook",
            UpdateTime => "PacketUpdateTime",
            OpenScreen => "PacketOpenScreen",
            WindowItems => "PacketWindowItems",
            CloseScreen => "PacketCloseScreen",
            InteractEntity => "PacketInteractEntity",
            ClickWindow => "PacketClickWindow",
            ChatCommand => "PacketChatCommand",
            ChatCommandSigned => "PacketChatCommandSigned",
            PlayerPosition => "PacketPlayerPosition",
            PlayerPositionLook => "PacketPlayerPositionLook",
            PlayerRotation => "PacketPlayerRotation",
            EntityMetadata => "PacketEntityMetadata",
            SpawnLiving => "PacketSpawnLiving",
            DestroyEntities => "PacketDestroyEntities",
            TeleportEntity => "PacketTeleportEntity",
            EntityPositionSync => "PacketEntityPositionSync",
            SetSlot => "PacketSetSlot",
            SetPlayerInventory => "PacketSetPlayerInventory",
            PickItemFromBlock => "PacketPickItemFromBlock",
            HeldItem => "PacketHeldItem",
            UseItem => "PacketUseItem",
            UseItemOn => "PacketUseItemOn",
            PlayerDigging => "PacketPlayerDigging",
            Transfer => "PacketTransfer",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum State {
    Handshaking,
    Status,
    Login,
    Configuration,
    Play,
}

impl State {
    const COUNT: usize = Self::Play as usize + 1;

    pub fn name(self) -> &'static str {
        match self {
            State::Handshaking => "HANDSHAKING",
            State::Status => "STATUS",
            State::Login => "LOGIN",
            State::Configuration => "CONFIGURATION",
            State::Play => "PLAY",
        }
    }
}

/// Per-version registry holding both id->kind (for decoding) and kind->id (for encoding),
/// equivalent to Java's PacketRegistry (packetsById / packetIdByClass).
#[derive(Default)]
pub struct PacketRegistry {
    pub id_to_kind: HashMap<i32, PacketKind>,
    pub kind_to_id: HashMap<PacketKind, i32>,
}

impl PacketRegistry {
    pub fn get_kind(&self, id: i32) -> Option<PacketKind> {
        self.id_to_kind.get(&id).copied()
    }

    pub fn get_id(&self, kind: PacketKind) -> Option<i32> {
        self.kind_to_id.get(&kind).copied()
    }

    fn register(&mut self, id: i32, kind: PacketKind) {
        self.id_to_kind.insert(id, kind);
        self.kind_to_id.insert(kind, id);
    }
}

struct Mapping {
    id: i32,
    from: Version,
    to: Version,
}

#[inline]
fn m(id: i32, from: Version, to: Version) -> Mapping {
    Mapping { id, from, to }
}

#[derive(Default)]
pub struct ProtocolMappings {
    by_version: Vec<Option<PacketRegistry>>,
}

impl ProtocolMappings {
    /// Equivalent to ProtocolMappings.getRegistry: fall back to the min version's registry.
    pub fn get_registry(&self, version: Version) -> Option<&PacketRegistry> {
        self.by_version
            .get(version.index())
            .and_then(Option::as_ref)
            .or_else(|| self.by_version.get(Version::min().index())?.as_ref())
    }

    fn register(&mut self, kind: PacketKind, mappings: &[Mapping]) {
        if self.by_version.is_empty() {
            self.by_version.resize_with(Version::VALUES.len(), || None);
        }
        for mapping in mappings {
            for version in &mut self.by_version[mapping.from.index()..=mapping.to.index()] {
                version
                    .get_or_insert_with(PacketRegistry::default)
                    .register(mapping.id, kind);
            }
        }
    }
}

#[derive(Default)]
struct DirMappings {
    server: ProtocolMappings,
    client: ProtocolMappings,
}

pub struct Registry {
    states: [DirMappings; State::COUNT],
}

impl Registry {
    pub fn server_registry(&self, state: State, version: Version) -> Option<&PacketRegistry> {
        self.states[state as usize].server.get_registry(version)
    }

    pub fn client_registry(&self, state: State, version: Version) -> Option<&PacketRegistry> {
        self.states[state as usize].client.get_registry(version)
    }

    fn build() -> Registry {
        use PacketKind::*;
        use Version::*;

        let min = Version::min();
        let max = Version::max();
        let mut states: [DirMappings; State::COUNT] = Default::default();

        // ---- HANDSHAKING ----
        {
            let mut server = ProtocolMappings::default();
            let client = ProtocolMappings::default();
            server.register(Handshake, &[m(0x00, min, max)]);
            states[State::Handshaking as usize] = DirMappings { server, client };
        }

        // ---- STATUS ----
        {
            let mut server = ProtocolMappings::default();
            let mut client = ProtocolMappings::default();
            server.register(StatusRequest, &[m(0x00, min, max)]);
            server.register(StatusPing, &[m(0x01, min, max)]);
            client.register(StatusResponse, &[m(0x00, min, max)]);
            client.register(StatusPing, &[m(0x01, min, max)]);
            states[State::Status as usize] = DirMappings { server, client };
        }

        // ---- LOGIN ----
        {
            let mut server = ProtocolMappings::default();
            let mut client = ProtocolMappings::default();
            server.register(LoginStart, &[m(0x00, min, max)]);
            server.register(LoginPluginResponse, &[m(0x02, min, max)]);
            server.register(LoginAcknowledged, &[m(0x03, V1_20_2, max)]);
            client.register(LoginDisconnect, &[m(0x00, min, max)]);
            client.register(LoginSuccess, &[m(0x02, min, max)]);
            client.register(SetCompression, &[m(0x03, V1_8, max)]);
            client.register(LoginPluginRequest, &[m(0x04, min, max)]);
            states[State::Login as usize] = DirMappings { server, client };
        }

        // ---- CONFIGURATION ----
        {
            let mut server = ProtocolMappings::default();
            let mut client = ProtocolMappings::default();
            client.register(
                PluginMessage,
                &[m(0x00, V1_20_2, V1_20_3), m(0x01, V1_20_5, max)],
            );
            client.register(
                Disconnect,
                &[m(0x01, V1_20_2, V1_20_3), m(0x02, V1_20_5, max)],
            );
            client.register(
                FinishConfiguration,
                &[m(0x02, V1_20_2, V1_20_3), m(0x03, V1_20_5, max)],
            );
            client.register(
                KeepAlive,
                &[m(0x03, V1_20_2, V1_20_3), m(0x04, V1_20_5, max)],
            );
            client.register(KnownPacks, &[m(0x0E, V1_20_5, V26_2), m(0x0F, V26_3, max)]);
            client.register(UpdateTags, &[m(0x0D, V1_20_5, V26_2), m(0x0E, V26_3, max)]);
            client.register(
                RegistryData,
                &[m(0x05, V1_20_2, V1_20_3), m(0x07, V1_20_5, max)],
            );

            server.register(
                PluginMessage,
                &[m(0x01, V1_20_2, V1_20_3), m(0x02, V1_20_5, max)],
            );
            server.register(
                FinishConfiguration,
                &[m(0x02, V1_20_2, V1_20_3), m(0x03, V1_20_5, max)],
            );
            server.register(
                KeepAlive,
                &[m(0x03, V1_20_2, V1_20_3), m(0x04, V1_20_5, max)],
            );
            server.register(KnownPacks, &[m(0x07, V1_20_5, max)]);
            states[State::Configuration as usize] = DirMappings { server, client };
        }

        // ---- PLAY ----
        {
            let mut server = ProtocolMappings::default();
            let mut client = ProtocolMappings::default();

            server.register(
                KeepAlive,
                &[
                    m(0x00, V1_7_2, V1_8),
                    m(0x0B, V1_9, V1_11_1),
                    m(0x0C, V1_12, V1_12),
                    m(0x0B, V1_12_1, V1_12_2),
                    m(0x0E, V1_13, V1_13_2),
                    m(0x0F, V1_14, V1_15_2),
                    m(0x10, V1_16, V1_16_4),
                    m(0x0F, V1_17, V1_18_2),
                    m(0x11, V1_19, V1_19),
                    m(0x12, V1_19_1, V1_19_1),
                    m(0x11, V1_19_3, V1_19_3),
                    m(0x12, V1_19_4, V1_20),
                    m(0x14, V1_20_2, V1_20_2),
                    m(0x15, V1_20_3, V1_20_3),
                    m(0x18, V1_20_5, V1_21),
                    m(0x1A, V1_21_2, V1_21_5),
                    m(0x1B, V1_21_6, V1_21_11),
                    m(0x1C, V26_1, max),
                ],
            );
            server.register(
                PluginMessage,
                &[
                    m(0x17, V1_7_2, V1_8),
                    m(0x09, V1_9, V1_11_1),
                    m(0x0A, V1_12, V1_12),
                    m(0x09, V1_12_1, V1_12_2),
                    m(0x0A, V1_13, V1_13_2),
                    m(0x0B, V1_14, V1_16_4),
                    m(0x0A, V1_17, V1_18_2),
                    m(0x0C, V1_19, V1_19),
                    m(0x0D, V1_19_1, V1_19_1),
                    m(0x0C, V1_19_3, V1_19_3),
                    m(0x0D, V1_19_4, V1_20),
                    m(0x0F, V1_20_2, V1_20_2),
                    m(0x10, V1_20_3, V1_20_3),
                    m(0x12, V1_20_5, V1_21),
                    m(0x14, V1_21_2, V1_21_5),
                    m(0x15, V1_21_6, V1_21_11),
                    m(0x16, V26_1, max),
                ],
            );
            client.register(
                Disconnect,
                &[
                    m(0x40, V1_7_2, V1_8),
                    m(0x1A, V1_9, V1_12_2),
                    m(0x1B, V1_13, V1_13_2),
                    m(0x1A, V1_14, V1_14_4),
                    m(0x1B, V1_15, V1_15_2),
                    m(0x1A, V1_16, V1_16_1),
                    m(0x19, V1_16_2, V1_16_4),
                    m(0x1A, V1_17, V1_18_2),
                    m(0x17, V1_19, V1_19),
                    m(0x19, V1_19_1, V1_19_1),
                    m(0x17, V1_19_3, V1_19_3),
                    m(0x1A, V1_19_4, V1_20),
                    m(0x1B, V1_20_2, V1_20_3),
                    m(0x1D, V1_20_5, V1_21_4),
                    m(0x1C, V1_21_5, V1_21_7),
                    m(0x20, V1_21_9, max),
                ],
            );
            client.register(
                DeclareCommands,
                &[
                    m(0x11, V1_13, V1_14_4),
                    m(0x12, V1_15, V1_15_2),
                    m(0x11, V1_16, V1_16_1),
                    m(0x10, V1_16_2, V1_16_4),
                    m(0x12, V1_17, V1_18_2),
                    m(0x0F, V1_19, V1_19_1),
                    m(0x0E, V1_19_3, V1_19_3),
                    m(0x10, V1_19_4, V1_20),
                    m(0x11, V1_20_2, V1_21_4),
                    m(0x10, V1_21_5, max),
                ],
            );
            client.register(
                Transfer,
                &[
                    m(0x73, V1_20_5, V1_21),
                    m(0x7A, V1_21_2, V1_21_7),
                    m(0x7F, V1_21_9, V1_21_11),
                    m(0x81, V26_1, V26_2),
                    m(0x84, V26_3, max),
                ],
            );
            client.register(
                JoinGame,
                &[
                    m(0x01, V1_7_2, V1_8),
                    m(0x23, V1_9, V1_12_2),
                    m(0x25, V1_13, V1_14_4),
                    m(0x26, V1_15, V1_15_2),
                    m(0x25, V1_16, V1_16_1),
                    m(0x24, V1_16_2, V1_16_4),
                    m(0x26, V1_17, V1_18_2),
                    m(0x23, V1_19, V1_19),
                    m(0x25, V1_19_1, V1_19_1),
                    m(0x24, V1_19_3, V1_19_3),
                    m(0x28, V1_19_4, V1_20),
                    m(0x29, V1_20_2, V1_20_3),
                    m(0x2B, V1_20_5, V1_21),
                    m(0x2C, V1_21_2, V1_21_4),
                    m(0x2B, V1_21_5, V1_21_7),
                    m(0x30, V1_21_9, V1_21_11),
                    m(0x31, V26_1, V26_2),
                    m(0x32, V26_3, max),
                ],
            );
            client.register(
                PluginMessage,
                &[
                    m(0x3F, V1_7_2, V1_8),
                    m(0x18, V1_9, V1_12_2),
                    m(0x19, V1_13, V1_13_2),
                    m(0x18, V1_14, V1_14_4),
                    m(0x19, V1_15, V1_15_2),
                    m(0x18, V1_16, V1_16_1),
                    m(0x17, V1_16_2, V1_16_4),
                    m(0x18, V1_17, V1_18_2),
                    m(0x15, V1_19, V1_19),
                    m(0x16, V1_19_1, V1_19_1),
                    m(0x15, V1_19_3, V1_19_3),
                    m(0x17, V1_19_4, V1_20),
                    m(0x18, V1_20_2, V1_20_3),
                    m(0x19, V1_20_5, V1_21_4),
                    m(0x18, V1_21_5, max),
                ],
            );
            client.register(
                PlayerAbilities,
                &[
                    m(0x39, V1_7_2, V1_8),
                    m(0x2B, V1_9, V1_12),
                    m(0x2C, V1_12_1, V1_12_2),
                    m(0x2E, V1_13, V1_13_2),
                    m(0x31, V1_14, V1_14_4),
                    m(0x32, V1_15, V1_15_2),
                    m(0x31, V1_16, V1_16_1),
                    m(0x30, V1_16_2, V1_16_4),
                    m(0x32, V1_17, V1_18_2),
                    m(0x2F, V1_19, V1_19),
                    m(0x31, V1_19_1, V1_19_1),
                    m(0x30, V1_19_3, V1_19_3),
                    m(0x34, V1_19_4, V1_20),
                    m(0x36, V1_20_2, V1_20_3),
                    m(0x38, V1_20_5, V1_21),
                    m(0x3A, V1_21_2, V1_21_4),
                    m(0x39, V1_21_5, V1_21_7),
                    m(0x3E, V1_21_9, V1_21_11),
                    m(0x40, V26_1, V26_2),
                    m(0x41, V26_3, max),
                ],
            );
            client.register(
                PlayerPositionAndLook,
                &[
                    m(0x08, V1_7_2, V1_8),
                    m(0x2E, V1_9, V1_12),
                    m(0x2F, V1_12_1, V1_12_2),
                    m(0x32, V1_13, V1_13_2),
                    m(0x35, V1_14, V1_14_4),
                    m(0x36, V1_15, V1_15_2),
                    m(0x35, V1_16, V1_16_1),
                    m(0x34, V1_16_2, V1_16_4),
                    m(0x38, V1_17, V1_18_2),
                    m(0x36, V1_19, V1_19),
                    m(0x39, V1_19_1, V1_19_1),
                    m(0x38, V1_19_3, V1_19_3),
                    m(0x3C, V1_19_4, V1_20),
                    m(0x3E, V1_20_2, V1_20_3),
                    m(0x40, V1_20_5, V1_21),
                    m(0x42, V1_21_2, V1_21_4),
                    m(0x41, V1_21_5, V1_21_7),
                    m(0x46, V1_21_9, V1_21_11),
                    m(0x48, V26_1, V26_2),
                    m(0x49, V26_3, max),
                ],
            );
            client.register(
                KeepAlive,
                &[
                    m(0x00, V1_7_2, V1_8),
                    m(0x1F, V1_9, V1_12_2),
                    m(0x21, V1_13, V1_13_2),
                    m(0x20, V1_14, V1_14_4),
                    m(0x21, V1_15, V1_15_2),
                    m(0x20, V1_16, V1_16_1),
                    m(0x1F, V1_16_2, V1_16_4),
                    m(0x21, V1_17, V1_18_2),
                    m(0x1E, V1_19, V1_19),
                    m(0x20, V1_19_1, V1_19_1),
                    m(0x1F, V1_19_3, V1_19_3),
                    m(0x23, V1_19_4, V1_20),
                    m(0x24, V1_20_2, V1_20_3),
                    m(0x26, V1_20_5, V1_21),
                    m(0x27, V1_21_2, V1_21_4),
                    m(0x26, V1_21_5, V1_21_7),
                    m(0x2B, V1_21_9, V1_21_11),
                    m(0x2C, V26_1, V26_2),
                    m(0x2D, V26_3, max),
                ],
            );
            client.register(
                ChatMessage,
                &[
                    m(0x02, V1_7_2, V1_8),
                    m(0x0F, V1_9, V1_12_2),
                    m(0x0E, V1_13, V1_14_4),
                    m(0x0F, V1_15, V1_15_2),
                    m(0x0E, V1_16, V1_16_4),
                    m(0x0F, V1_17, V1_18_2),
                    m(0x5F, V1_19, V1_19),
                    m(0x62, V1_19_1, V1_19_1),
                    m(0x60, V1_19_3, V1_19_3),
                    m(0x64, V1_19_4, V1_20),
                    m(0x67, V1_20_2, V1_20_2),
                    m(0x69, V1_20_3, V1_20_3),
                    m(0x6C, V1_20_5, V1_21),
                    m(0x73, V1_21_2, V1_21_4),
                    m(0x72, V1_21_5, V1_21_7),
                    m(0x77, V1_21_9, V1_21_11),
                    m(0x79, V26_1, V26_2),
                    m(0x7C, V26_3, max),
                ],
            );
            client.register(
                BossBar,
                &[
                    m(0x0C, V1_9, V1_14_4),
                    m(0x0D, V1_15, V1_15_2),
                    m(0x0C, V1_16, V1_16_4),
                    m(0x0D, V1_17, V1_18_2),
                    m(0x0A, V1_19, V1_19_3),
                    m(0x0B, V1_19_4, V1_20),
                    m(0x0A, V1_20_2, V1_21_4),
                    m(0x09, V1_21_5, max),
                ],
            );
            client.register(
                PlayerInfo,
                &[
                    m(0x38, V1_7_2, V1_8),
                    m(0x2D, V1_9, V1_12),
                    m(0x2E, V1_12_1, V1_12_2),
                    m(0x30, V1_13, V1_13_2),
                    m(0x33, V1_14, V1_14_4),
                    m(0x34, V1_15, V1_15_2),
                    m(0x33, V1_16, V1_16_1),
                    m(0x32, V1_16_2, V1_16_4),
                    m(0x36, V1_17, V1_18_2),
                    m(0x34, V1_19, V1_19),
                    m(0x37, V1_19_1, V1_19_1),
                    m(0x36, V1_19_3, V1_19_3),
                    m(0x3A, V1_19_4, V1_20),
                    m(0x3C, V1_20_2, V1_20_3),
                    m(0x3E, V1_20_5, V1_21),
                    m(0x40, V1_21_2, V1_21_4),
                    m(0x3F, V1_21_5, V1_21_7),
                    m(0x44, V1_21_9, V1_21_11),
                    m(0x46, V26_1, V26_2),
                    m(0x47, V26_3, max),
                ],
            );
            client.register(
                PlayerInfoRemove,
                &[
                    m(0x35, V1_19_3, V1_19_3),
                    m(0x39, V1_19_4, V1_20),
                    m(0x3B, V1_20_2, V1_20_3),
                    m(0x3D, V1_20_5, V1_21),
                    m(0x3F, V1_21_2, V1_21_4),
                    m(0x3E, V1_21_5, V1_21_7),
                    m(0x43, V1_21_9, V1_21_11),
                    m(0x45, V26_1, V26_2),
                    m(0x46, V26_3, max),
                ],
            );
            client.register(
                Teams,
                &[
                    m(0x3E, V1_7_2, V1_8),
                    m(0x41, V1_9, V1_12),
                    m(0x44, V1_12_1, V1_12_2),
                    m(0x47, V1_13, V1_13_2),
                    m(0x4B, V1_14, V1_14_4),
                    m(0x4C, V1_15, V1_16_4),
                    m(0x55, V1_17, V1_18_2),
                    m(0x56, V1_19, V1_19),
                    m(0x59, V1_19_1, V1_19_1),
                    m(0x57, V1_19_3, V1_19_3),
                    m(0x5B, V1_19_4, V1_20),
                    m(0x5D, V1_20_2, V1_20_2),
                    m(0x5F, V1_20_3, V1_20_3),
                    m(0x60, V1_20_5, V1_21),
                    m(0x67, V1_21_2, V1_21_4),
                    m(0x66, V1_21_5, V1_21_7),
                    m(0x6B, V1_21_9, V1_21_11),
                    m(0x6D, V26_1, V26_2),
                    m(0x6F, V26_3, max),
                ],
            );
            client.register(
                ScoreboardObjective,
                &[
                    m(0x3B, V1_7_2, V1_8),
                    m(0x3F, V1_9, V1_12),
                    m(0x42, V1_12_1, V1_12_2),
                    m(0x45, V1_13, V1_13_2),
                    m(0x49, V1_14, V1_14_4),
                    m(0x4A, V1_15, V1_16_4),
                    m(0x53, V1_17, V1_19),
                    m(0x56, V1_19_1, V1_19_1),
                    m(0x54, V1_19_3, V1_19_3),
                    m(0x58, V1_19_4, V1_20),
                    m(0x5A, V1_20_2, V1_20_2),
                    m(0x5C, V1_20_3, V1_20_3),
                    m(0x5E, V1_20_5, V1_21),
                    m(0x64, V1_21_2, V1_21_4),
                    m(0x63, V1_21_5, V1_21_7),
                    m(0x68, V1_21_9, V1_21_11),
                    m(0x6A, V26_1, V26_2),
                    m(0x6C, V26_3, max),
                ],
            );
            client.register(
                DisplayScoreboard,
                &[
                    m(0x3D, V1_7_2, V1_8),
                    m(0x38, V1_9, V1_12),
                    m(0x3A, V1_12_1, V1_12_2),
                    m(0x3E, V1_13, V1_13_2),
                    m(0x42, V1_14, V1_14_4),
                    m(0x43, V1_15, V1_16_4),
                    m(0x4C, V1_17, V1_18_2),
                    m(0x4C, V1_19, V1_19),
                    m(0x4F, V1_19_1, V1_19_1),
                    m(0x4D, V1_19_3, V1_19_3),
                    m(0x51, V1_19_4, V1_20),
                    m(0x53, V1_20_2, V1_20_2),
                    m(0x55, V1_20_3, V1_20_3),
                    m(0x57, V1_20_5, V1_21),
                    m(0x5C, V1_21_2, V1_21_4),
                    m(0x5B, V1_21_5, V1_21_7),
                    m(0x60, V1_21_9, V1_21_11),
                    m(0x62, V26_1, V26_2),
                    m(0x64, V26_3, max),
                ],
            );
            client.register(
                UpdateScore,
                &[
                    m(0x3C, V1_7_2, V1_8),
                    m(0x42, V1_9, V1_12),
                    m(0x45, V1_12_1, V1_12_2),
                    m(0x48, V1_13, V1_13_2),
                    m(0x4C, V1_14, V1_14_4),
                    m(0x4D, V1_15, V1_16_4),
                    m(0x56, V1_17, V1_18_2),
                    m(0x57, V1_19, V1_19),
                    m(0x5A, V1_19_1, V1_19_1),
                    m(0x58, V1_19_3, V1_19_3),
                    m(0x5C, V1_19_4, V1_20),
                    m(0x5E, V1_20_2, V1_20_2),
                    m(0x60, V1_20_3, V1_20_3),
                    m(0x61, V1_20_5, V1_21),
                    m(0x68, V1_21_2, V1_21_4),
                    m(0x67, V1_21_5, V1_21_7),
                    m(0x6C, V1_21_9, V1_21_11),
                    m(0x6E, V26_1, V26_2),
                    m(0x70, V26_3, max),
                ],
            );
            client.register(
                ResetScore,
                &[
                    m(0x42, V1_20_3, V1_20_3),
                    m(0x44, V1_20_5, V1_21),
                    m(0x49, V1_21_2, V1_21_4),
                    m(0x48, V1_21_5, V1_21_7),
                    m(0x4D, V1_21_9, V1_21_11),
                    m(0x4F, V26_1, V26_2),
                    m(0x50, V26_3, max),
                ],
            );
            client.register(
                TitleLegacy,
                &[
                    m(0x45, V1_8, V1_11_1),
                    m(0x47, V1_12, V1_12),
                    m(0x48, V1_12_1, V1_12_2),
                    m(0x4B, V1_13, V1_13_2),
                    m(0x4F, V1_14, V1_14_4),
                    m(0x50, V1_15, V1_15_2),
                    m(0x4F, V1_16, V1_16_4),
                ],
            );
            client.register(
                TitleSetTitle,
                &[
                    m(0x59, V1_17, V1_17_1),
                    m(0x5A, V1_18, V1_19),
                    m(0x5D, V1_19_1, V1_19_1),
                    m(0x5B, V1_19_3, V1_19_3),
                    m(0x5F, V1_19_4, V1_20),
                    m(0x61, V1_20_2, V1_20_2),
                    m(0x63, V1_20_3, V1_20_3),
                    m(0x65, V1_20_5, V1_21),
                    m(0x6C, V1_21_2, V1_21_4),
                    m(0x6B, V1_21_5, V1_21_7),
                    m(0x70, V1_21_9, V1_21_11),
                    m(0x72, V26_1, V26_2),
                    m(0x74, V26_3, max),
                ],
            );
            client.register(
                TitleSetSubTitle,
                &[
                    m(0x57, V1_17, V1_17_1),
                    m(0x58, V1_18, V1_19),
                    m(0x5B, V1_19_1, V1_19_1),
                    m(0x59, V1_19_3, V1_19_3),
                    m(0x5D, V1_19_4, V1_20),
                    m(0x5F, V1_20_2, V1_20_2),
                    m(0x61, V1_20_3, V1_20_3),
                    m(0x63, V1_20_5, V1_21),
                    m(0x6A, V1_21_2, V1_21_4),
                    m(0x69, V1_21_5, V1_21_7),
                    m(0x6E, V1_21_9, V1_21_11),
                    m(0x70, V26_1, V26_2),
                    m(0x72, V26_3, max),
                ],
            );
            client.register(
                TitleTimes,
                &[
                    m(0x5A, V1_17, V1_17_1),
                    m(0x5B, V1_18, V1_19),
                    m(0x5E, V1_19_1, V1_19_1),
                    m(0x5C, V1_19_3, V1_19_3),
                    m(0x60, V1_19_4, V1_20),
                    m(0x62, V1_20_2, V1_20_2),
                    m(0x64, V1_20_3, V1_20_3),
                    m(0x66, V1_20_5, V1_21),
                    m(0x6D, V1_21_2, V1_21_4),
                    m(0x6C, V1_21_5, V1_21_7),
                    m(0x71, V1_21_9, V1_21_11),
                    m(0x73, V26_1, V26_2),
                    m(0x75, V26_3, max),
                ],
            );
            client.register(
                PlayerListHeader,
                &[
                    m(0x47, V1_8, V1_8),
                    m(0x48, V1_9, V1_9_2),
                    m(0x47, V1_9_4, V1_11_1),
                    m(0x49, V1_12, V1_12),
                    m(0x4A, V1_12_1, V1_12_2),
                    m(0x4E, V1_13, V1_13_2),
                    m(0x53, V1_14, V1_14_4),
                    m(0x54, V1_15, V1_15_2),
                    m(0x53, V1_16, V1_16_4),
                    m(0x5E, V1_17, V1_17_1),
                    m(0x5F, V1_18, V1_18_2),
                    m(0x60, V1_19, V1_19),
                    m(0x63, V1_19_1, V1_19_1),
                    m(0x61, V1_19_3, V1_19_3),
                    m(0x65, V1_19_4, V1_20),
                    m(0x68, V1_20_2, V1_20_2),
                    m(0x6A, V1_20_3, V1_20_3),
                    m(0x6D, V1_20_5, V1_21),
                    m(0x74, V1_21_2, V1_21_4),
                    m(0x73, V1_21_5, V1_21_7),
                    m(0x78, V1_21_9, V1_21_11),
                    m(0x7A, V26_1, V26_2),
                    m(0x7D, V26_3, max),
                ],
            );
            client.register(
                SpawnPosition,
                &[
                    m(0x4C, V1_19_3, V1_19_3),
                    m(0x50, V1_19_4, V1_20),
                    m(0x52, V1_20_2, V1_20_2),
                    m(0x54, V1_20_3, V1_20_3),
                    m(0x56, V1_20_5, V1_21),
                    m(0x5B, V1_21_2, V1_21_4),
                    m(0x5A, V1_21_5, V1_21_7),
                    m(0x5F, V1_21_9, V1_21_11),
                    m(0x61, V26_1, V26_2),
                    m(0x63, V26_3, max),
                ],
            );
            client.register(
                GameEvent,
                &[
                    m(0x20, V1_20_3, V1_20_3),
                    m(0x22, V1_20_5, V1_21),
                    m(0x23, V1_21_2, V1_21_4),
                    m(0x22, V1_21_5, V1_21_7),
                    m(0x26, V1_21_9, V26_2),
                    m(0x27, V26_3, max),
                ],
            );
            client.register(
                SetCenterChunk,
                &[
                    m(0x40, V1_14, V1_14_4),
                    m(0x41, V1_15, V1_15_2),
                    m(0x40, V1_16, V1_16_4),
                    m(0x49, V1_17, V1_18_2),
                    m(0x48, V1_19, V1_19),
                    m(0x4B, V1_19_1, V1_19_1),
                    m(0x4A, V1_19_3, V1_19_3),
                    m(0x4E, V1_19_4, V1_20),
                    m(0x50, V1_20_2, V1_20_2),
                    m(0x52, V1_20_3, V1_20_3),
                    m(0x54, V1_20_5, V1_21),
                    m(0x58, V1_21_2, V1_21_4),
                    m(0x57, V1_21_5, V1_21_7),
                    m(0x5C, V1_21_9, V1_21_11),
                    m(0x5E, V26_1, V26_2),
                    m(0x60, V26_3, max),
                ],
            );
            client.register(
                ChunkData,
                &[
                    m(0x21, V1_8, V1_8),
                    m(0x20, V1_9, V1_12_2),
                    m(0x22, V1_13, V1_13_2),
                    m(0x21, V1_14, V1_14_4),
                    m(0x22, V1_15, V1_15_2),
                    m(0x21, V1_16, V1_16_1),
                    m(0x20, V1_16_2, V1_16_4),
                    m(0x22, V1_17, V1_17_1),
                ],
            );
            client.register(
                UpdateLight,
                &[
                    m(0x24, V1_14, V1_14_4),
                    m(0x25, V1_15, V1_15_2),
                    m(0x24, V1_16, V1_16_1),
                    m(0x23, V1_16_2, V1_16_4),
                    m(0x25, V1_17, V1_17_1),
                ],
            );
            client.register(
                ChunkWithLight,
                &[
                    m(0x22, V1_18, V1_18_2),
                    m(0x1F, V1_19, V1_19),
                    m(0x21, V1_19_1, V1_19_1),
                    m(0x20, V1_19_3, V1_19_3),
                    m(0x24, V1_19_4, V1_20),
                    m(0x25, V1_20_2, V1_20_3),
                    m(0x27, V1_20_5, V1_21),
                    m(0x28, V1_21_2, V1_21_4),
                    m(0x27, V1_21_5, V1_21_7),
                    m(0x2C, V1_21_9, V1_21_11),
                    m(0x2D, V26_1, V26_2),
                    m(0x2E, V26_3, max),
                ],
            );
            client.register(
                WorldBorder,
                &[
                    m(0x44, V1_8, V1_8),
                    m(0x35, V1_9, V1_11_1),
                    m(0x37, V1_12, V1_12),
                    m(0x38, V1_12_1, V1_12_2),
                    m(0x3B, V1_13, V1_13_2),
                    m(0x3D, V1_14, V1_14_4),
                    m(0x3E, V1_15, V1_15_2),
                    m(0x3D, V1_16, V1_16_4),
                    m(0x20, V1_17, V1_18_2),
                    m(0x1D, V1_19, V1_19),
                    m(0x1F, V1_19_1, V1_19_1),
                    m(0x1E, V1_19_3, V1_19_3),
                    m(0x22, V1_19_4, V1_20),
                    m(0x23, V1_20_2, V1_20_3),
                    m(0x25, V1_20_5, V1_21),
                    m(0x26, V1_21_2, V1_21_4),
                    m(0x25, V1_21_5, V1_21_7),
                    m(0x2A, V1_21_9, V1_21_11),
                    m(0x2B, V26_1, V26_2),
                    m(0x2C, V26_3, max),
                ],
            );
            server.register(
                PickItemFromBlock,
                &[
                    m(0x22, V1_21_4, V1_21_5),
                    m(0x23, V1_21_6, V1_21_11),
                    m(0x24, V26_1, V26_3),
                ],
            );
            client.register(
                SetPlayerInventory,
                &[
                    m(0x66, V1_21_2, V1_21_4),
                    m(0x65, V1_21_5, V1_21_7),
                    m(0x6A, V1_21_9, V1_21_11),
                    m(0x6C, V26_1, V26_2),
                    m(0x6E, V26_3, max),
                ],
            );

            // Chat (pre-1.19 `/cmd` in the chat packet) and Chat Command (1.19+).
            server.register(
                ChatMessage,
                &[
                    m(0x01, V1_7_2, V1_8),
                    m(0x02, V1_9, V1_11_1),
                    m(0x03, V1_12, V1_12),
                    m(0x02, V1_12_1, V1_13_2),
                    m(0x03, V1_14, V1_18_2),
                ],
            );
            server.register(
                ChatCommand,
                &[
                    m(0x03, V1_19, V1_19),
                    m(0x04, V1_19_1, V1_21),
                    m(0x05, V1_21_2, V1_21_5),
                    m(0x06, V1_21_6, V1_21_11),
                    m(0x07, V26_1, V26_3),
                ],
            );
            server.register(
                ChatCommandSigned,
                &[
                    m(0x05, V1_20_5, V1_21),
                    m(0x06, V1_21_2, V1_21_5),
                    m(0x07, V1_21_6, V1_21_11),
                    m(0x08, V26_1, V26_3),
                ],
            );
            server.register(
                InteractEntity,
                &[
                    m(0x02, V1_7_2, V1_8),
                    m(0x0A, V1_9, V1_11_1),
                    m(0x0B, V1_12, V1_12),
                    m(0x0A, V1_12_1, V1_12_2),
                    m(0x0D, V1_13, V1_13_2),
                    m(0x0E, V1_14, V1_16_4),
                    m(0x0D, V1_17, V1_18_2),
                    m(0x0F, V1_19, V1_19),
                    m(0x10, V1_19_1, V1_19_1),
                    m(0x0F, V1_19_3, V1_19_3),
                    m(0x10, V1_19_4, V1_20),
                    m(0x12, V1_20_2, V1_20_2),
                    m(0x13, V1_20_3, V1_20_3),
                    m(0x16, V1_20_5, V1_21),
                    m(0x18, V1_21_2, V1_21_5),
                    m(0x19, V1_21_6, V1_21_11),
                    m(0x1A, V26_1, max),
                ],
            );
            server.register(
                ClickWindow,
                &[
                    m(0x0E, V1_7_2, V1_8),
                    m(0x07, V1_9, V1_11_1),
                    m(0x08, V1_12, V1_12),
                    m(0x07, V1_12_1, V1_12_2),
                    m(0x08, V1_13, V1_13_2),
                    m(0x09, V1_14, V1_16_4),
                    m(0x08, V1_17, V1_18_2),
                    m(0x0A, V1_19, V1_19),
                    m(0x0B, V1_19_1, V1_19_1),
                    m(0x0A, V1_19_3, V1_19_3),
                    m(0x0B, V1_19_4, V1_20),
                    m(0x0D, V1_20_2, V1_20_3),
                    m(0x0E, V1_20_5, V1_21),
                    m(0x10, V1_21_2, V1_21_5),
                    m(0x11, V1_21_6, V1_21_11),
                    m(0x12, V26_1, max),
                ],
            );
            server.register(
                CloseScreen,
                &[
                    m(0x0D, V1_7_2, V1_8),
                    m(0x08, V1_9, V1_11_1),
                    m(0x09, V1_12, V1_12),
                    m(0x08, V1_12_1, V1_12_2),
                    m(0x09, V1_13, V1_13_2),
                    m(0x0A, V1_14, V1_16_4),
                    m(0x09, V1_17, V1_18_2),
                    m(0x0B, V1_19, V1_19),
                    m(0x0C, V1_19_1, V1_19_1),
                    m(0x0B, V1_19_3, V1_19_3),
                    m(0x0C, V1_19_4, V1_20),
                    m(0x0E, V1_20_2, V1_20_3),
                    m(0x0F, V1_20_5, V1_21),
                    m(0x11, V1_21_2, V1_21_5),
                    m(0x12, V1_21_6, V1_21_11),
                    m(0x13, V26_1, max),
                ],
            );
            server.register(
                PlayerPosition,
                &[
                    m(0x04, V1_7_2, V1_8),
                    m(0x0C, V1_9, V1_11_1),
                    m(0x0E, V1_12, V1_12),
                    m(0x0D, V1_12_1, V1_12_2),
                    m(0x10, V1_13, V1_13_2),
                    m(0x11, V1_14, V1_15_2),
                    m(0x12, V1_16, V1_16_4),
                    m(0x11, V1_17, V1_18_2),
                    m(0x13, V1_19, V1_19),
                    m(0x14, V1_19_1, V1_19_1),
                    m(0x13, V1_19_3, V1_19_3),
                    m(0x14, V1_19_4, V1_20),
                    m(0x16, V1_20_2, V1_20_2),
                    m(0x17, V1_20_3, V1_20_3),
                    m(0x1A, V1_20_5, V1_21),
                    m(0x1C, V1_21_2, V1_21_5),
                    m(0x1D, V1_21_6, V1_21_11),
                    m(0x1E, V26_1, max),
                ],
            );
            server.register(
                PlayerRotation,
                &[
                    m(0x05, V1_7_2, V1_8),
                    m(0x0E, V1_9, V1_11_1),
                    m(0x10, V1_12, V1_12),
                    m(0x0F, V1_12_1, V1_12_2),
                    m(0x12, V1_13, V1_13_2),
                    m(0x13, V1_14, V1_15_2),
                    m(0x14, V1_16, V1_16_4),
                    m(0x13, V1_17, V1_18_2),
                    m(0x15, V1_19, V1_19),
                    m(0x16, V1_19_1, V1_19_1),
                    m(0x15, V1_19_3, V1_19_3),
                    m(0x16, V1_19_4, V1_20),
                    m(0x18, V1_20_2, V1_20_2),
                    m(0x19, V1_20_3, V1_20_3),
                    m(0x1C, V1_20_5, V1_21),
                    m(0x1E, V1_21_2, V1_21_5),
                    m(0x1F, V1_21_6, V1_21_11),
                    m(0x20, V26_1, max),
                ],
            );
            server.register(
                HeldItem,
                &[
                    m(0x09, V1_7_2, V1_8),
                    m(0x17, V1_9, V1_11_1),
                    m(0x1A, V1_12, V1_12),
                    m(0x1B, V1_12_1, V1_12_2),
                    m(0x21, V1_13, V1_13_2),
                    m(0x23, V1_14, V1_16_1),
                    m(0x24, V1_16_2, V1_16_4),
                    m(0x25, V1_17, V1_18_2),
                    m(0x27, V1_19, V1_19),
                    m(0x28, V1_19_1, V1_19_1),
                    m(0x27, V1_19_3, V1_19_3),
                    m(0x28, V1_19_4, V1_20),
                    m(0x2B, V1_20_2, V1_20_2),
                    m(0x2C, V1_20_3, V1_20_3),
                    m(0x2F, V1_20_5, V1_21),
                    m(0x31, V1_21_2, V1_21_2),
                    m(0x33, V1_21_4, V1_21_5),
                    m(0x34, V1_21_6, V1_21_11),
                    m(0x35, V26_1, V26_2),
                    m(0x36, V26_3, max),
                ],
            );
            server.register(
                PlayerAbilities,
                &[
                    m(0x13, V1_7_2, V1_8),
                    m(0x12, V1_9, V1_11_1),
                    m(0x13, V1_12, V1_12_2),
                    m(0x17, V1_13, V1_13_2),
                    m(0x19, V1_14, V1_15_2),
                    m(0x1A, V1_16, V1_16_4),
                    m(0x19, V1_17, V1_18_2),
                    m(0x1B, V1_19, V1_19),
                    m(0x1C, V1_19_1, V1_19_1),
                    m(0x1B, V1_19_3, V1_19_3),
                    m(0x1C, V1_19_4, V1_20),
                    m(0x1F, V1_20_2, V1_20_2),
                    m(0x20, V1_20_3, V1_20_3),
                    m(0x23, V1_20_5, V1_21),
                    m(0x25, V1_21_2, V1_21_2),
                    m(0x26, V1_21_4, V1_21_5),
                    m(0x27, V1_21_6, V1_21_11),
                    m(0x28, V26_1, max),
                ],
            );
            server.register(
                PlayerDigging,
                &[
                    m(0x07, V1_7_2, V1_8),
                    m(0x13, V1_9, V1_11_1),
                    m(0x14, V1_12, V1_12_2),
                    m(0x18, V1_13, V1_13_2),
                    m(0x1A, V1_14, V1_15_2),
                    m(0x1B, V1_16, V1_16_4),
                    m(0x1A, V1_17, V1_18_2),
                    m(0x1C, V1_19, V1_19),
                    m(0x1D, V1_19_1, V1_19_1),
                    m(0x1C, V1_19_3, V1_19_3),
                    m(0x1D, V1_19_4, V1_20),
                    m(0x20, V1_20_2, V1_20_2),
                    m(0x21, V1_20_3, V1_20_3),
                    m(0x24, V1_20_5, V1_21),
                    m(0x26, V1_21_2, V1_21_2),
                    m(0x27, V1_21_4, V1_21_5),
                    m(0x28, V1_21_6, V1_21_11),
                    m(0x29, V26_1, max),
                ],
            );
            server.register(
                UseItemOn,
                &[
                    m(0x08, V1_7_2, V1_8),
                    m(0x1C, V1_9, V1_11_1),
                    m(0x1E, V1_12, V1_12),
                    m(0x1F, V1_12_1, V1_12_2),
                    m(0x29, V1_13, V1_13_2),
                    m(0x2C, V1_14, V1_16_1),
                    m(0x2D, V1_16_2, V1_16_4),
                    m(0x2E, V1_17, V1_18_2),
                    m(0x30, V1_19, V1_19),
                    m(0x31, V1_19_1, V1_19_1),
                    m(0x30, V1_19_3, V1_19_3),
                    m(0x31, V1_19_4, V1_20),
                    m(0x34, V1_20_2, V1_20_2),
                    m(0x35, V1_20_3, V1_20_3),
                    m(0x38, V1_20_5, V1_21),
                    m(0x3A, V1_21_2, V1_21_2),
                    m(0x3C, V1_21_4, V1_21_4),
                    m(0x3E, V1_21_5, V1_21_5),
                    m(0x3F, V1_21_6, V1_21_11),
                    m(0x42, V26_1, max),
                ],
            );
            server.register(
                UseItem,
                &[
                    m(0x1D, V1_9, V1_11_1),
                    m(0x1F, V1_12, V1_12),
                    m(0x20, V1_12_1, V1_12_2),
                    m(0x2A, V1_13, V1_13_2),
                    m(0x2D, V1_14, V1_16_1),
                    m(0x2E, V1_16_2, V1_16_4),
                    m(0x2F, V1_17, V1_18_2),
                    m(0x31, V1_19, V1_19),
                    m(0x32, V1_19_1, V1_19_1),
                    m(0x31, V1_19_3, V1_19_3),
                    m(0x32, V1_19_4, V1_20),
                    m(0x35, V1_20_2, V1_20_2),
                    m(0x36, V1_20_3, V1_20_3),
                    m(0x39, V1_20_5, V1_21),
                    m(0x3B, V1_21_2, V1_21_2),
                    m(0x3D, V1_21_4, V1_21_4),
                    m(0x3F, V1_21_5, V1_21_5),
                    m(0x40, V1_21_6, V1_21_11),
                    m(0x43, V26_1, max),
                ],
            );
            server.register(
                PlayerPositionLook,
                &[
                    m(0x06, V1_7_2, V1_8),
                    m(0x0D, V1_9, V1_11_1),
                    m(0x0F, V1_12, V1_12),
                    m(0x0E, V1_12_1, V1_12_2),
                    m(0x11, V1_13, V1_13_2),
                    m(0x12, V1_14, V1_15_2),
                    m(0x13, V1_16, V1_16_4),
                    m(0x12, V1_17, V1_18_2),
                    m(0x14, V1_19, V1_19),
                    m(0x15, V1_19_1, V1_19_1),
                    m(0x14, V1_19_3, V1_19_3),
                    m(0x15, V1_19_4, V1_20),
                    m(0x17, V1_20_2, V1_20_2),
                    m(0x18, V1_20_3, V1_20_3),
                    m(0x1B, V1_20_5, V1_21),
                    m(0x1D, V1_21_2, V1_21_5),
                    m(0x1E, V1_21_6, V1_21_11),
                    m(0x1F, V26_1, max),
                ],
            );

            client.register(
                SpawnPlayer,
                &[
                    m(0x0C, V1_7_2, V1_8),
                    m(0x05, V1_9, V1_15_2),
                    m(0x04, V1_16, V1_18_2),
                    m(0x02, V1_19, V1_19_3),
                    m(0x03, V1_19_4, V1_20),
                ],
            );
            client.register(
                SpawnEntity,
                &[m(0x00, V1_9, V1_19_3), m(0x01, V1_19_4, max)],
            );
            client.register(
                EntityHeadLook,
                &[
                    m(0x19, V1_7_2, V1_8),
                    m(0x34, V1_9, V1_11_1),
                    m(0x35, V1_12, V1_12),
                    m(0x36, V1_12_1, V1_12_2),
                    m(0x39, V1_13, V1_13_2),
                    m(0x3B, V1_14, V1_14_4),
                    m(0x3C, V1_15, V1_15_2),
                    m(0x3B, V1_16, V1_16_1),
                    m(0x3A, V1_16_2, V1_16_4),
                    m(0x3E, V1_17, V1_18_2),
                    m(0x3C, V1_19, V1_19),
                    m(0x3F, V1_19_1, V1_19_1),
                    m(0x3E, V1_19_3, V1_19_3),
                    m(0x42, V1_19_4, V1_20),
                    m(0x44, V1_20_2, V1_20_2),
                    m(0x46, V1_20_3, V1_20_3),
                    m(0x48, V1_20_5, V1_21),
                    m(0x4D, V1_21_2, V1_21_4),
                    m(0x4C, V1_21_5, V1_21_7),
                    m(0x51, V1_21_9, V1_21_11),
                    m(0x53, V26_1, V26_2),
                    m(0x55, V26_3, max),
                ],
            );
            client.register(
                UpdateTime,
                &[
                    m(0x03, V1_7_2, V1_8),
                    m(0x44, V1_9, V1_11_1),
                    m(0x46, V1_12, V1_12),
                    m(0x47, V1_12_1, V1_12_2),
                    m(0x4A, V1_13, V1_13_2),
                    m(0x4E, V1_14, V1_14_4),
                    m(0x4F, V1_15, V1_15_2),
                    m(0x4E, V1_16, V1_16_4),
                    m(0x58, V1_17, V1_17_1),
                    m(0x59, V1_18, V1_19),
                    m(0x5C, V1_19_1, V1_19_1),
                    m(0x5A, V1_19_3, V1_19_3),
                    m(0x5E, V1_19_4, V1_20),
                    m(0x60, V1_20_2, V1_20_2),
                    m(0x62, V1_20_3, V1_20_3),
                    m(0x64, V1_20_5, V1_21),
                    m(0x6B, V1_21_2, V1_21_4),
                    m(0x6A, V1_21_5, V1_21_7),
                    m(0x6F, V1_21_9, V1_21_11),
                    m(0x71, V26_1, V26_2),
                    m(0x73, V26_3, max),
                ],
            );
            client.register(
                OpenScreen,
                &[
                    m(0x2D, V1_7_2, V1_8),
                    m(0x13, V1_9, V1_13_2),
                    m(0x2E, V1_14, V1_14_4),
                    m(0x2F, V1_15, V1_15_2),
                    m(0x2E, V1_16, V1_16_1),
                    m(0x2D, V1_16_2, V1_16_4),
                    m(0x2E, V1_17, V1_18_2),
                    m(0x2B, V1_19, V1_19),
                    m(0x2D, V1_19_1, V1_19_1),
                    m(0x2C, V1_19_3, V1_19_3),
                    m(0x30, V1_19_4, V1_20),
                    m(0x31, V1_20_2, V1_20_3),
                    m(0x33, V1_20_5, V1_21),
                    m(0x35, V1_21_2, V1_21_4),
                    m(0x34, V1_21_5, V1_21_7),
                    m(0x39, V1_21_9, V1_21_11),
                    m(0x3B, V26_1, V26_2),
                    m(0x3C, V26_3, max),
                ],
            );
            client.register(
                WindowItems,
                &[
                    m(0x30, V1_7_2, V1_8),
                    m(0x14, V1_9, V1_12_2),
                    m(0x15, V1_13, V1_13_2),
                    m(0x14, V1_14, V1_14_4),
                    m(0x15, V1_15, V1_15_2),
                    m(0x14, V1_16, V1_16_1),
                    m(0x13, V1_16_2, V1_16_4),
                    m(0x14, V1_17, V1_18_2),
                    m(0x11, V1_19, V1_19_1),
                    m(0x10, V1_19_3, V1_19_3),
                    m(0x12, V1_19_4, V1_20),
                    m(0x13, V1_20_2, V1_21_4),
                    m(0x12, V1_21_5, max),
                ],
            );
            client.register(
                CloseScreen,
                &[
                    m(0x2E, V1_7_2, V1_8),
                    m(0x12, V1_9, V1_13_2),
                    m(0x13, V1_14, V1_14_4),
                    m(0x14, V1_15, V1_15_2),
                    m(0x13, V1_16, V1_16_1),
                    m(0x12, V1_16_2, V1_16_4),
                    m(0x13, V1_17, V1_18_2),
                    m(0x10, V1_19, V1_19_1),
                    m(0x0F, V1_19_3, V1_19_3),
                    m(0x11, V1_19_4, V1_20),
                    m(0x12, V1_20_2, V1_21_4),
                    m(0x11, V1_21_5, max),
                ],
            );
            client.register(
                EntityMetadata,
                &[
                    m(0x1C, V1_7_2, V1_8),
                    m(0x39, V1_9, V1_11_1),
                    m(0x3B, V1_12, V1_12),
                    m(0x3C, V1_12_1, V1_12_2),
                    m(0x3F, V1_13, V1_13_2),
                    m(0x43, V1_14, V1_14_4),
                    m(0x44, V1_15, V1_16_4),
                    m(0x4D, V1_17, V1_19),
                    m(0x50, V1_19_1, V1_19_1),
                    m(0x4E, V1_19_3, V1_19_3),
                    m(0x52, V1_19_4, V1_20),
                    m(0x54, V1_20_2, V1_20_2),
                    m(0x56, V1_20_3, V1_20_3),
                    m(0x58, V1_20_5, V1_21),
                    m(0x5D, V1_21_2, V1_21_4),
                    m(0x5C, V1_21_5, V1_21_7),
                    m(0x61, V1_21_9, V1_21_11),
                    m(0x63, V26_1, V26_2),
                    m(0x65, V26_3, max),
                ],
            );
            client.register(
                SpawnLiving,
                &[
                    m(0x0F, V1_7_2, V1_8),
                    m(0x03, V1_9, V1_15_2),
                    m(0x02, V1_16, V1_18_2),
                ],
            );
            client.register(
                DestroyEntities,
                &[
                    m(0x13, V1_7_2, V1_8),
                    m(0x30, V1_9, V1_12),
                    m(0x31, V1_12_1, V1_12_2),
                    m(0x35, V1_13, V1_13_2),
                    m(0x37, V1_14, V1_14_4),
                    m(0x38, V1_15, V1_15_2),
                    m(0x36, V1_16, V1_16_4),
                    m(0x3A, V1_17, V1_18_2),
                    m(0x38, V1_19, V1_19),
                    m(0x3B, V1_19_1, V1_19_1),
                    m(0x3A, V1_19_3, V1_19_3),
                    m(0x3E, V1_19_4, V1_20),
                    m(0x40, V1_20_2, V1_20_3),
                    m(0x42, V1_20_5, V1_21),
                    m(0x47, V1_21_2, V1_21_4),
                    m(0x46, V1_21_5, V1_21_7),
                    m(0x4B, V1_21_9, V1_21_11),
                    m(0x4D, V26_1, V26_2),
                    m(0x4E, V26_3, max),
                ],
            );
            client.register(
                TeleportEntity,
                &[
                    m(0x18, V1_7_2, V1_8),
                    m(0x4A, V1_9, V1_12),
                    m(0x4B, V1_12_1, V1_12_2),
                    m(0x50, V1_13, V1_13_2),
                    m(0x56, V1_14, V1_14_4),
                    m(0x57, V1_15, V1_16_4),
                    m(0x61, V1_17, V1_17_1),
                    m(0x62, V1_18, V1_18_2),
                    m(0x66, V1_19, V1_19),
                    m(0x69, V1_19_1, V1_19_1),
                    m(0x67, V1_19_3, V1_19_3),
                    m(0x6B, V1_19_4, V1_20),
                    m(0x6D, V1_20_2, V1_20_2),
                    m(0x6F, V1_20_3, V1_20_3),
                    m(0x70, V1_20_5, V1_21),
                    m(0x77, V1_21_2, V1_21_4),
                    m(0x76, V1_21_5, V1_21_7),
                    m(0x7B, V1_21_9, V1_21_11),
                    m(0x7D, V26_1, V26_2),
                    m(0x80, V26_3, max),
                ],
            );
            client.register(
                EntityPositionSync,
                &[
                    m(0x20, V1_21_2, V1_21_4),
                    m(0x1F, V1_21_5, V1_21_7),
                    m(0x23, V1_21_9, V1_21_11),
                    m(0x23, V26_1, V26_3),
                ],
            );
            client.register(
                SetSlot,
                &[
                    m(0x2F, V1_7_2, V1_8),
                    m(0x16, V1_9, V1_12_2),
                    m(0x17, V1_13, V1_13_2),
                    m(0x16, V1_14, V1_14_4),
                    m(0x17, V1_15, V1_15_2),
                    m(0x16, V1_16, V1_16_1),
                    m(0x15, V1_16_2, V1_16_4),
                    m(0x16, V1_17, V1_18_2),
                    m(0x13, V1_19, V1_19_1),
                    m(0x12, V1_19_3, V1_19_3),
                    m(0x14, V1_19_4, V1_20),
                    m(0x15, V1_20_2, V1_21_4),
                    m(0x14, V1_21_5, max),
                ],
            );

            states[State::Play as usize] = DirMappings { server, client };
        }

        Registry { states }
    }
}

/// Global, lazily-built packet registry (equivalent to the static State enum init).
pub fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(Registry::build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_id() {
        let reg = registry();
        let r = reg
            .server_registry(State::Handshaking, Version::V1_8)
            .unwrap();
        assert_eq!(r.get_kind(0x00), Some(PacketKind::Handshake));
    }

    #[test]
    fn inventory_updates_use_versioned_packet_ids() {
        for (version, contents, slot) in [
            (Version::V1_8, 0x30, 0x2F),
            (Version::V1_13_2, 0x15, 0x17),
            (Version::V1_14_4, 0x14, 0x16),
            (Version::V1_15_2, 0x15, 0x17),
            (Version::V1_16_1, 0x14, 0x16),
            (Version::V1_16_2, 0x13, 0x15),
            (Version::V1_17_1, 0x14, 0x16),
            (Version::V1_19_3, 0x10, 0x12),
            (Version::V1_21_4, 0x13, 0x15),
            (Version::V26_3, 0x12, 0x14),
        ] {
            let packets = registry().client_registry(State::Play, version).unwrap();
            assert_eq!(
                packets.get_id(PacketKind::WindowItems),
                Some(contents),
                "{version:?}"
            );
            assert_eq!(
                packets.get_id(PacketKind::SetSlot),
                Some(slot),
                "{version:?}"
            );
        }
    }

    #[test]
    fn login_success_client_id() {
        let reg = registry();
        let r = reg.client_registry(State::Login, Version::V1_8).unwrap();
        assert_eq!(r.get_id(PacketKind::LoginSuccess), Some(0x02));
        assert_eq!(r.get_id(PacketKind::LoginDisconnect), Some(0x00));
        assert_eq!(r.get_id(PacketKind::LoginPluginRequest), Some(0x04));
    }

    #[test]
    fn play_keepalive_client_ids() {
        let reg = registry();
        // 1.8: 0x00
        let r = reg.client_registry(State::Play, Version::V1_8).unwrap();
        assert_eq!(r.get_id(PacketKind::KeepAlive), Some(0x00));
        // 1.20.2: 0x24
        let r = reg.client_registry(State::Play, Version::V1_20_2).unwrap();
        assert_eq!(r.get_id(PacketKind::KeepAlive), Some(0x24));
        // 26.1: 0x2C
        let r = reg.client_registry(State::Play, Version::V26_1).unwrap();
        assert_eq!(r.get_id(PacketKind::KeepAlive), Some(0x2C));
    }

    #[test]
    fn play_transfer_client_ids() {
        let cases = [
            (Version::V1_20_3, None),
            (Version::V1_20_5, Some(0x73)),
            (Version::V1_21, Some(0x73)),
            (Version::V1_21_2, Some(0x7A)),
            (Version::V1_21_7, Some(0x7A)),
            (Version::V1_21_9, Some(0x7F)),
            (Version::V1_21_11, Some(0x7F)),
            (Version::V26_1, Some(0x81)),
            (Version::V26_2, Some(0x81)),
            (Version::V26_3, Some(0x84)),
        ];
        for (version, id) in cases {
            let play = registry().client_registry(State::Play, version).unwrap();
            assert_eq!(play.get_id(PacketKind::Transfer), id, "{version:?}");
            if let Some(id) = id {
                assert_eq!(play.get_kind(id), Some(PacketKind::Transfer), "{version:?}");
            }
        }
    }

    #[test]
    fn v26_3_registry_matches_configuration_and_play_packet_report() {
        let registry = registry();
        let version = Version::V26_3;
        let configuration = registry
            .client_registry(State::Configuration, version)
            .unwrap();
        assert_eq!(configuration.get_id(PacketKind::UpdateTags), Some(0x0E));
        assert_eq!(configuration.get_id(PacketKind::KnownPacks), Some(0x0F));

        let clientbound = registry.client_registry(State::Play, version).unwrap();
        for (kind, id) in [
            (PacketKind::JoinGame, 0x32),
            (PacketKind::KeepAlive, 0x2D),
            (PacketKind::ChunkWithLight, 0x2E),
            (PacketKind::Teams, 0x6F),
            (PacketKind::ChatMessage, 0x7C),
            (PacketKind::EntityPositionSync, 0x23),
        ] {
            assert_eq!(clientbound.get_id(kind), Some(id));
            assert_eq!(clientbound.get_kind(id), Some(kind));
        }

        let serverbound = registry.server_registry(State::Play, version).unwrap();
        for (kind, id) in [
            (PacketKind::ChatCommand, 0x07),
            (PacketKind::ChatCommandSigned, 0x08),
            (PacketKind::HeldItem, 0x36),
            (PacketKind::UseItemOn, 0x42),
            (PacketKind::UseItem, 0x43),
        ] {
            assert_eq!(serverbound.get_id(kind), Some(id));
            assert_eq!(serverbound.get_kind(id), Some(kind));
        }
    }

    #[test]
    fn v26_1_and_v26_2_movement_and_action_ids_match_the_packet_report() {
        let registry = registry();
        for version in [Version::V26_1, Version::V26_2] {
            let clientbound = registry.client_registry(State::Play, version).unwrap();
            assert_eq!(
                clientbound.get_kind(0x23),
                Some(PacketKind::EntityPositionSync)
            );
            let serverbound = registry.server_registry(State::Play, version).unwrap();
            assert_eq!(serverbound.get_kind(0x07), Some(PacketKind::ChatCommand));
            assert_eq!(
                serverbound.get_kind(0x08),
                Some(PacketKind::ChatCommandSigned)
            );
            assert_eq!(serverbound.get_kind(0x42), Some(PacketKind::UseItemOn));
            assert_eq!(serverbound.get_kind(0x43), Some(PacketKind::UseItem));
        }
    }

    #[test]
    fn join_game_ids() {
        let reg = registry();
        // 1.20.5/1.20.6 share protocol 766 -> id 0x2B
        let r = reg.client_registry(State::Play, Version::V1_20_5).unwrap();
        assert_eq!(r.get_id(PacketKind::JoinGame), Some(0x2B));
    }

    #[test]
    fn legacy_world_packets_use_distinct_chunk_and_light_ids() {
        for (version, chunk_id, light_id) in [
            (Version::V1_8, 0x21, None),
            (Version::V1_13, 0x22, None),
            (Version::V1_14, 0x21, Some(0x24)),
            (Version::V1_16_4, 0x20, Some(0x23)),
            (Version::V1_17_1, 0x22, Some(0x25)),
        ] {
            let r = registry().client_registry(State::Play, version).unwrap();
            assert_eq!(r.get_kind(chunk_id), Some(PacketKind::ChunkData));
            assert_eq!(r.get_id(PacketKind::UpdateLight), light_id);
            assert_eq!(r.get_id(PacketKind::ChunkWithLight), None);
        }
        let r = registry()
            .client_registry(State::Play, Version::V1_18)
            .unwrap();
        assert_eq!(r.get_kind(0x22), Some(PacketKind::ChunkWithLight));
        assert_eq!(r.get_id(PacketKind::ChunkData), None);
        assert_eq!(r.get_kind(0x49), Some(PacketKind::SetCenterChunk));
    }

    #[test]
    fn world_border_and_pick_item_have_versioned_ids() {
        let r = registry()
            .client_registry(State::Play, Version::V1_8)
            .unwrap();
        assert_eq!(r.get_kind(0x44), Some(PacketKind::WorldBorder));
        let r = registry()
            .client_registry(State::Play, Version::V1_17)
            .unwrap();
        assert_eq!(r.get_kind(0x20), Some(PacketKind::WorldBorder));

        let r = registry()
            .server_registry(State::Play, Version::V1_21_2)
            .unwrap();
        assert_eq!(r.get_id(PacketKind::PickItemFromBlock), None);
        for (version, border_id, pick_id, slot_id) in [
            (Version::V1_21_4, 0x26, 0x22, 0x66),
            (Version::V1_21_11, 0x2A, 0x23, 0x6A),
            (Version::V26_3, 0x2C, 0x24, 0x6E),
        ] {
            let incoming = registry().server_registry(State::Play, version).unwrap();
            assert_eq!(
                incoming.get_kind(pick_id),
                Some(PacketKind::PickItemFromBlock)
            );
            let outgoing = registry().client_registry(State::Play, version).unwrap();
            assert_eq!(outgoing.get_kind(border_id), Some(PacketKind::WorldBorder));
            assert_eq!(
                outgoing.get_kind(slot_id),
                Some(PacketKind::SetPlayerInventory)
            );
        }
    }

    #[test]
    fn play_teams_client_ids() {
        let reg = registry();
        let r = reg.client_registry(State::Play, Version::V1_8).unwrap();
        assert_eq!(r.get_id(PacketKind::Teams), Some(0x3E));
        let r = reg.client_registry(State::Play, Version::V1_20_5).unwrap();
        assert_eq!(r.get_id(PacketKind::Teams), Some(0x60));
        assert_eq!(r.get_id(PacketKind::PlayerInfoRemove), Some(0x3D));
        let r = reg.client_registry(State::Play, Version::V1_21_5).unwrap();
        assert_eq!(r.get_id(PacketKind::Teams), Some(0x66));
        let r = reg.client_registry(State::Play, Version::V26_1).unwrap();
        assert_eq!(r.get_id(PacketKind::Teams), Some(0x6D));
    }

    #[test]
    fn play_scoreboard_client_ids() {
        let reg = registry();
        let r = reg.client_registry(State::Play, Version::V1_8).unwrap();
        assert_eq!(r.get_id(PacketKind::ScoreboardObjective), Some(0x3B));
        assert_eq!(r.get_id(PacketKind::UpdateScore), Some(0x3C));
        assert_eq!(r.get_id(PacketKind::DisplayScoreboard), Some(0x3D));
        let r = reg.client_registry(State::Play, Version::V1_20_5).unwrap();
        assert_eq!(r.get_id(PacketKind::ScoreboardObjective), Some(0x5E));
        assert_eq!(r.get_id(PacketKind::DisplayScoreboard), Some(0x57));
        assert_eq!(r.get_id(PacketKind::UpdateScore), Some(0x61));
        assert_eq!(r.get_id(PacketKind::ResetScore), Some(0x44));
        let r = reg.client_registry(State::Play, Version::V26_2).unwrap();
        assert_eq!(r.get_id(PacketKind::DisplayScoreboard), Some(98));
        assert_eq!(r.get_id(PacketKind::ScoreboardObjective), Some(106));
        assert_eq!(r.get_id(PacketKind::ResetScore), Some(79));
        assert_eq!(r.get_id(PacketKind::UpdateScore), Some(110));
        assert_eq!(r.get_id(PacketKind::SetCenterChunk), Some(94));
    }

    #[test]
    fn play_visibility_and_use_item_ids() {
        let reg = registry();
        let r = reg.client_registry(State::Play, Version::V1_8).unwrap();
        assert_eq!(r.get_id(PacketKind::DestroyEntities), Some(0x13));
        assert_eq!(r.get_id(PacketKind::TeleportEntity), Some(0x18));
        let r = reg.client_registry(State::Play, Version::V1_20_5).unwrap();
        assert_eq!(r.get_id(PacketKind::DestroyEntities), Some(0x42));
        assert_eq!(r.get_id(PacketKind::TeleportEntity), Some(0x70));
        let r = reg.client_registry(State::Play, Version::V1_21_2).unwrap();
        assert_eq!(r.get_id(PacketKind::EntityPositionSync), Some(0x20));
        let r = reg.server_registry(State::Play, Version::V1_21_2).unwrap();
        assert_eq!(r.get_id(PacketKind::UseItem), Some(0x3B));
        assert_eq!(r.get_id(PacketKind::HeldItem), Some(0x31));
        assert_eq!(r.get_id(PacketKind::PlayerRotation), Some(0x1E));
    }

    #[test]
    fn config_server_registration_order_matches_java() {
        let reg = registry();
        // On 1.20.2/1.20.3 serverbound: 0x01 = PluginMessage, and 0x02 is shadowed by
        // FinishConfiguration (registered after PluginMessage's 0x02 mapping) — exactly
        // mirroring Java's last-registered-wins in packetsById. This is the protocol-correct
        // result (1.20.2 serverbound: plugin message = 0x01, finish config = 0x02).
        let r = reg
            .server_registry(State::Configuration, Version::V1_20_2)
            .unwrap();
        assert_eq!(r.get_kind(0x01), Some(PacketKind::PluginMessage));
        assert_eq!(r.get_kind(0x02), Some(PacketKind::FinishConfiguration));

        // On 1.20.5+: plugin message = 0x02, finish config = 0x03.
        let r = reg
            .server_registry(State::Configuration, Version::V1_20_5)
            .unwrap();
        assert_eq!(r.get_kind(0x02), Some(PacketKind::PluginMessage));
        assert_eq!(r.get_kind(0x03), Some(PacketKind::FinishConfiguration));
    }

    #[test]
    fn no_packet_id_collisions_in_any_state_or_version() {
        let reg = registry();
        for state in [
            State::Handshaking,
            State::Status,
            State::Login,
            State::Configuration,
            State::Play,
        ] {
            for &ver in Version::VALUES {
                if !ver.is_supported() {
                    continue;
                }
                for (dir, table) in [
                    ("server", reg.server_registry(state, ver)),
                    ("client", reg.client_registry(state, ver)),
                ] {
                    let Some(table) = table else { continue };
                    assert_eq!(
                        table.id_to_kind.len(),
                        table.kind_to_id.len(),
                        "collision in {state:?} {dir} {ver:?}: id_to_kind={} != kind_to_id={}",
                        table.id_to_kind.len(),
                        table.kind_to_id.len(),
                    );
                    for (&kind, &id) in &table.kind_to_id {
                        assert_eq!(
                            table.get_kind(id),
                            Some(kind),
                            "collision in {state:?} {dir} {ver:?}: {kind:?} mapped to 0x{id:02X}, but 0x{id:02X} maps to {:?}",
                            table.get_kind(id)
                        );
                    }
                }
            }
        }
    }
}
