// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use bytes::Bytes;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::configuration::HollowConfig;
use crate::constants;
use crate::packets::configuration::finish::PacketFinishConfiguration;
use crate::packets::configuration::known_packs::PacketKnownPacks;
use crate::packets::configuration::registry_data::PacketRegistryData;
use crate::packets::configuration::update_tags::PacketUpdateTags;
use crate::packets::play::boss_bar::PacketBossBar;
use crate::packets::play::chat_message::{PacketChatMessage, PositionLegacy};
use crate::packets::play::chunk_legacy::{LegacyChunk, LegacyChunkLight};
use crate::packets::play::chunk_with_light::{PacketChunkWithLight, prepare_plains_biome};
use crate::packets::play::declare_commands::PacketDeclareCommands;
use crate::packets::play::game_event::PacketGameEvent;
use crate::packets::play::login::PacketLogin;
use crate::packets::play::player_abilities::PacketPlayerAbilities;
use crate::packets::play::player_info::PacketPlayerInfo;
use crate::packets::play::player_list_header::PacketPlayerListHeader;
use crate::packets::play::plugin_message::PacketPluginMessage;
use crate::packets::play::set_center_chunk::PacketSetCenterChunk;
use crate::packets::play::spawn_position::PacketSpawnPosition;
use crate::packets::play::title_legacy::{PacketTitleLegacy, TitleAction};
use crate::packets::play::title_set_subtitle::PacketTitleSetSubTitle;
use crate::packets::play::title_set_title::PacketTitleSetTitle;
use crate::packets::play::title_times::PacketTitleTimes;
use crate::packets::play::update_time::PacketUpdateTime;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, State, Version};
use hollow_protocol::uuid_util;
use hollow_protocol::{ByteMessage, PacketSnapshot};
use hollow_text::legacy;
use hollow_world::{DimensionRegistry, SchematicWorld, VersionedDimension};

use super::client_connection::encode_framed;
use super::known_packs::offered_core_packs;

#[derive(Default)]
struct JoinFrames {
    play: OnceLock<PlayJoinFrames>,
    registries: OnceLock<Bytes>,
    known_registries: OnceLock<Bytes>,
}

pub(crate) struct PlayJoinFrames {
    pub(crate) header: Bytes,
    pub(crate) time_before_self_tab: Bytes,
    pub(crate) terrain: Bytes,
    pub(crate) presentation: Bytes,
}

pub struct PacketSnapshots {
    packet_spawn_position: PacketSpawnPosition,
    packet_player_abilities: PacketPlayerAbilities,
    packet_player_info: PacketPlayerInfo,
    packet_declare_commands: PacketDeclareCommands,
    pub(crate) packet_plugin_message: Option<PacketPluginMessage>,
    packet_join_message: Option<PacketChatMessage>,
    packet_boss_bar: Option<PacketBossBar>,
    packet_header_and_footer: Option<PacketPlayerListHeader>,
    pub packet_title_title: Option<PacketSnapshot>,
    pub packet_title_subtitle: Option<PacketSnapshot>,
    pub packet_title_times: Option<PacketSnapshot>,
    pub packet_title_legacy_title: Option<PacketSnapshot>,
    pub packet_title_legacy_subtitle: Option<PacketSnapshot>,
    pub packet_title_legacy_times: Option<PacketSnapshot>,
    pub packet_known_packs: PacketSnapshot,
    pub(crate) packet_finish_configuration: PacketFinishConfiguration,
    schematic: Option<Arc<SchematicWorld>>,
    schematic_builder: Option<Arc<Semaphore>>,
    chunk_positions: Vec<(i32, i32)>,
    packet_start_waiting_chunks: PacketGameEvent,
    frames: Vec<JoinFrames>,
}

impl PacketSnapshots {
    pub(crate) fn schematic(&self) -> Option<&SchematicWorld> {
        self.schematic.as_deref()
    }

    pub(crate) fn needs_schematic(&self, version: Version) -> bool {
        self.schematic_builder.is_some()
            && version.more_or_equal(Version::V1_13)
            && self.frames[version as usize].play.get().is_none()
    }

    pub(crate) async fn prepare_schematic(
        server: &Arc<crate::server::hollow_server::HollowServer>,
        version: Version,
    ) -> Result<(), tokio::task::JoinError> {
        let snapshots = &server.snapshots;
        let Some(builder) = &snapshots.schematic_builder else {
            return Ok(());
        };
        let cache = &snapshots.frames[version as usize].play;
        if version.less(Version::V1_13) || cache.get().is_some() {
            return Ok(());
        }
        let permit = builder
            .clone()
            .acquire_owned()
            .await
            .expect("open schematic builder");
        if cache.get().is_some() {
            return Ok(());
        }
        let server = Arc::clone(server);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            server.snapshots.play_frames(version, &server.config);
        })
        .await
    }

    pub(crate) fn play_frames(&self, version: Version, config: &HollowConfig) -> &PlayJoinFrames {
        self.frames[version as usize].play.get_or_init(|| {
            let registry = DimensionRegistry::load();
            let key = config.dimension_type.key();
            let dimensions: HashMap<_, _> = registry
                .find_dimension(version, &key)
                .map(|dimension| (version, dimension))
                .into_iter()
                .collect();
            let dimension = VersionedDimension::new(
                key,
                config.dimension_type.legacy_dimension_id(),
                dimensions,
            );
            let mut chunk = PacketChunkWithLight::from_dimension(0, 0, &dimension);
            let mut join = PacketLogin::with_dimension(dimension);
            join.entity_id = config.player.entity_id;
            join.enable_respawn_screen = true;
            join.flat = true;
            join.game_mode = config.player.game_mode;
            join.secure_profile = config.secure_profile;
            join.hardcore = config.world.hardcore;
            join.max_players = config.max_players;
            join.reduced_debug_info = config.player.reduced_debug_info;
            join.view_distance = config.world.view_distance;
            join.simulation_distance = config.world.view_distance;
            join.sea_level = 63;

            let threshold = if version.less(Version::V1_8) {
                -1
            } else {
                config.compression_threshold
            };
            let level = config.compression_level;
            let append = |wire: &mut Vec<u8>, packet: &dyn PacketOut| {
                wire.extend_from_slice(&encode_framed(
                    packet,
                    State::Play,
                    version,
                    threshold,
                    level,
                ));
            };
            let mut header = Vec::new();
            append(&mut header, &join);
            append(&mut header, &self.packet_player_abilities);
            if version.more_or_equal(Version::V1_19_3) {
                append(&mut header, &self.packet_spawn_position);
            }

            let time = PacketUpdateTime {
                world_age: 0,
                time_of_day: config.world.time,
                tick_day_time: !config.world.lock_time,
            };
            let mut wire = Vec::new();
            let time_before_self_tab = if config.player.tab_self {
                encode_framed(&time, State::Play, version, threshold, level)
            } else {
                append(&mut wire, &time);
                Bytes::new()
            };
            if version.more_or_equal(Version::V1_20_3) {
                append(&mut wire, &self.packet_start_waiting_chunks);
            }
            if version.more_or_equal(Version::V1_14)
                && (version.more_or_equal(Version::V1_18) || self.schematic.is_some())
                && !self.chunk_positions.is_empty()
            {
                append(
                    &mut wire,
                    &PacketSetCenterChunk {
                        chunk_x: block_to_chunk(config.spawn.x),
                        chunk_z: block_to_chunk(config.spawn.z),
                    },
                );
            }
            if version.more_or_equal(Version::V1_18) {
                prepare_plains_biome(version, &registry);
                chunk.schematic = self.schematic.clone();
                for &(x, z) in &self.chunk_positions {
                    chunk.x = x;
                    chunk.z = z;
                    append(&mut wire, &chunk);
                }
            } else if version.more_or_equal(Version::V1_13)
                && let Some(world) = self.schematic()
            {
                let has_sky = config.dimension_type.legacy_dimension_id() == 0;
                for &(x, z) in &self.chunk_positions {
                    let chunk = LegacyChunk::new(world, version, x, z, has_sky);
                    append(&mut wire, &chunk);
                    if version.more_or_equal(Version::V1_14) {
                        append(&mut wire, &LegacyChunkLight(&chunk));
                    }
                }
            }
            if config.presentation.use_player_list || version == Version::V1_16_4 {
                append(&mut wire, &self.packet_player_info);
            }

            let mut presentation = Vec::new();
            let mut push_presentation = |packet: &dyn PacketOut| append(&mut presentation, packet);
            if version.more_or_equal(Version::V1_13) {
                push_presentation(&self.packet_declare_commands);
                // 1.20.2+ already receives minecraft:brand during Configuration.
                if version.less(Version::V1_20_2)
                    && let Some(brand) = &self.packet_plugin_message
                {
                    push_presentation(brand);
                }
            }
            if let Some(boss_bar) = &self.packet_boss_bar
                && version.more_or_equal(Version::V1_9)
            {
                push_presentation(boss_bar);
            }
            if let Some(join_message) = &self.packet_join_message {
                push_presentation(join_message);
            }
            for packet in self.title_packets(version).into_iter().flatten() {
                push_presentation(packet);
            }
            if let Some(header) = &self.packet_header_and_footer
                && version.more_or_equal(Version::V1_8)
            {
                push_presentation(header);
            }

            PlayJoinFrames {
                header: header.into_boxed_slice().into(),
                time_before_self_tab,
                terrain: wire.into_boxed_slice().into(),
                presentation: presentation.into_boxed_slice().into(),
            }
        })
    }

    pub(crate) fn title_packets(&self, version: Version) -> [Option<&PacketSnapshot>; 3] {
        if version.more_or_equal(Version::V1_17) {
            [
                self.packet_title_title.as_ref(),
                self.packet_title_subtitle.as_ref(),
                self.packet_title_times.as_ref(),
            ]
        } else if version.more_or_equal(Version::V1_8) {
            [
                self.packet_title_legacy_title.as_ref(),
                self.packet_title_legacy_subtitle.as_ref(),
                self.packet_title_legacy_times.as_ref(),
            ]
        } else {
            [None; 3]
        }
    }

    pub(crate) fn registry_frames(
        &self,
        version: Version,
        known: bool,
        config: &HollowConfig,
    ) -> Bytes {
        let frames = &self.frames[version as usize];
        let cache = if known {
            &frames.known_registries
        } else {
            &frames.registries
        };
        cache
            .get_or_init(|| {
                let registry = DimensionRegistry::load();
                let mut wire = Vec::new();
                let mut append = |packet: &dyn PacketOut| {
                    wire.extend_from_slice(&encode_framed(
                        packet,
                        State::Configuration,
                        version,
                        config.compression_threshold,
                        config.compression_level,
                    ));
                };
                if version.less(Version::V1_20_5) {
                    append(&PacketRegistryData {
                        metadata_writer: Box::new(move |buf, v| {
                            buf.write_compound_tag(registry.codec_1_20(), v)
                        }),
                    });
                } else if config.compact_join {
                    for metadata_writer in
                        registry.create_compact_registries_for_version(version, !known)
                    {
                        append(&PacketRegistryData { metadata_writer });
                    }
                    if version.more_or_equal(Version::V1_21_6) {
                        append(&PacketUpdateTags {
                            registry: &registry,
                            compact: true,
                        });
                    }
                } else {
                    for metadata_writer in registry.create_registries_for_version(version, !known) {
                        append(&PacketRegistryData { metadata_writer });
                    }
                    append(&PacketUpdateTags {
                        registry: &registry,
                        compact: false,
                    });
                }
                Bytes::from(wire.into_boxed_slice())
            })
            .clone()
    }

    pub fn init(config: &HollowConfig) -> PacketSnapshots {
        let player_list_name: String = config
            .presentation
            .player_list_username
            .chars()
            .take(16)
            .collect();
        let uuid = uuid_util::offline_mode_uuid(&player_list_name);

        let mut player_abilities = PacketPlayerAbilities::default();
        player_abilities.flying_speed = config.player.flying_speed;
        player_abilities.flying = config.player.flying || config.player.game_mode == 3;
        player_abilities.can_fly = config.player.allow_flight || config.player.game_mode == 3;
        player_abilities.creative = config.player.game_mode == 1;
        player_abilities.field_of_view = 0.1;

        let spawn_position = PacketSpawnPosition {
            dimension_key: config.dimension_type.key(),
            x: config.spawn.x as i64,
            y: config.spawn.y as i64,
            z: config.spawn.z as i64,
            yaw: config.spawn.yaw,
            pitch: config.spawn.pitch,
        };

        let declare_commands = crate::play::commands::declare_packet(config);

        let player_info = PacketPlayerInfo {
            game_mode: config.player.game_mode,
            username: player_list_name,
            uuid,
            properties: Vec::new(),
            listed: true,
            display_name: None,
            remove: false,
        };

        let packet_plugin_message = if config.presentation.use_brand_name {
            let mut bm = ByteMessage::new();
            bm.write_string(&legacy::serialize_section(&config.presentation.brand_name));
            Some(PacketPluginMessage {
                channel: constants::BRAND_CHANNEL.to_string(),
                data: bm.to_byte_array(),
            })
        } else {
            None
        };

        let packet_header_and_footer = if config.presentation.use_header_and_footer {
            Some(PacketPlayerListHeader {
                header: config.presentation.player_list_header.clone(),
                footer: config.presentation.player_list_footer.clone(),
            })
        } else {
            None
        };

        let packet_join_message = if config.presentation.use_join_message {
            Some(PacketChatMessage {
                message: config.presentation.join_message.clone(),
                position: PositionLegacy::SystemMessage,
                sender: Uuid::new_v4(),
            })
        } else {
            None
        };

        let packet_boss_bar = if config.presentation.use_boss_bar {
            Some(PacketBossBar {
                uuid: Uuid::new_v4(),
                boss_bar: config
                    .presentation
                    .boss_bar
                    .clone()
                    .expect("boss bar enabled"),
                flags: 0,
            })
        } else {
            None
        };

        let (
            title_title,
            title_subtitle,
            title_times,
            title_legacy_title,
            title_legacy_subtitle,
            title_legacy_times,
        ) = if config.presentation.use_title {
            let title = config.presentation.title.clone().expect("title enabled");
            let packet_title = PacketTitleSetTitle {
                title: title.title.clone(),
            };
            let packet_subtitle = PacketTitleSetSubTitle {
                subtitle: title.subtitle.clone(),
            };
            let packet_times = PacketTitleTimes {
                fade_in: title.fade_in,
                stay: title.stay,
                fade_out: title.fade_out,
            };

            let make_legacy = |action: TitleAction| PacketTitleLegacy {
                action,
                title: PacketTitleSetTitle {
                    title: title.title.clone(),
                },
                subtitle: PacketTitleSetSubTitle {
                    subtitle: title.subtitle.clone(),
                },
                times: PacketTitleTimes {
                    fade_in: title.fade_in,
                    stay: title.stay,
                    fade_out: title.fade_out,
                },
            };

            (
                Some(PacketSnapshot::of(&packet_title)),
                Some(PacketSnapshot::of(&packet_subtitle)),
                Some(PacketSnapshot::of(&packet_times)),
                Some(PacketSnapshot::of(&make_legacy(TitleAction::SetTitle))),
                Some(PacketSnapshot::of(&make_legacy(TitleAction::SetSubtitle))),
                Some(PacketSnapshot::of(&make_legacy(
                    TitleAction::SetTimesAndDisplay,
                ))),
            )
        } else {
            (None, None, None, None, None, None)
        };

        let packet_known_packs =
            PacketSnapshot::build(PacketKind::KnownPacks, Version::VALUES, |v, buf| {
                let p = PacketKnownPacks {
                    known_packs: offered_core_packs(v),
                };
                p.encode(buf, v);
            });

        let schematic = config.world.schematic_path.as_ref().and_then(|path| {
            match hollow_world::SchematicWorld::load(path) {
                Ok(world) => {
                    crate::server::log::info(format!(
                        "Loaded schematic {} ({}x{}x{})",
                        path.display(),
                        world.width,
                        world.height,
                        world.length
                    ));
                    Some(std::sync::Arc::new(world))
                }
                Err(e) => {
                    crate::server::log::error(format!("Failed to load schematic: {e}"));
                    None
                }
            }
        });

        let spawn_chunk = (
            block_to_chunk(config.spawn.x),
            block_to_chunk(config.spawn.z),
        );
        let chunk_positions = chunk_positions(
            config.world.view_distance,
            spawn_chunk,
            schematic.as_ref().map(|w| w.chunk_range()),
        );

        PacketSnapshots {
            packet_spawn_position: spawn_position,
            packet_player_abilities: player_abilities,
            packet_player_info: player_info,
            packet_declare_commands: declare_commands,
            packet_plugin_message,
            packet_join_message,
            packet_boss_bar,
            packet_header_and_footer,
            packet_title_title: title_title,
            packet_title_subtitle: title_subtitle,
            packet_title_times: title_times,
            packet_title_legacy_title: title_legacy_title,
            packet_title_legacy_subtitle: title_legacy_subtitle,
            packet_title_legacy_times: title_legacy_times,
            packet_known_packs,
            packet_finish_configuration: PacketFinishConfiguration,
            schematic_builder: schematic.as_ref().map(|_| Arc::new(Semaphore::new(1))),
            schematic,
            chunk_positions,
            packet_start_waiting_chunks: PacketGameEvent {
                event_type: 13,
                value: 0.0,
            },
            frames: Version::VALUES
                .iter()
                .map(|_| JoinFrames::default())
                .collect(),
        }
    }
}

/// Inclusive chunk XZ window sent on join, sized to match the advertised view distance.
fn chunk_positions(
    view_distance: i32,
    center: (i32, i32),
    schematic: Option<(i32, i32, i32, i32)>,
) -> Vec<(i32, i32)> {
    let radius = view_distance.max(1);
    let spawn_window = (
        center.0.saturating_sub(radius),
        center.1.saturating_sub(radius),
        center.0.saturating_add(radius),
        center.1.saturating_add(radius),
    );
    let mut positions = Vec::new();
    for x in spawn_window.0..=spawn_window.2 {
        for z in spawn_window.1..=spawn_window.3 {
            positions.push((x, z));
        }
    }
    if let Some((min_x, min_z, max_x, max_z)) = schematic {
        let schematic_window = (
            min_x.saturating_sub(radius),
            min_z.saturating_sub(radius),
            max_x.saturating_add(radius),
            max_z.saturating_add(radius),
        );
        for x in schematic_window.0..=schematic_window.2 {
            for z in schematic_window.1..=schematic_window.3 {
                let inside_spawn = x >= spawn_window.0
                    && x <= spawn_window.2
                    && z >= spawn_window.1
                    && z <= spawn_window.3;
                if !inside_spawn {
                    positions.push((x, z));
                }
            }
        }
    }
    positions
}

pub(crate) fn block_to_chunk(coordinate: f64) -> i32 {
    (coordinate / 16.0).floor() as i32
}

#[cfg(test)]
mod tests {
    use super::chunk_positions;

    #[test]
    fn view_distance_2_void_is_5x5() {
        let chunks = chunk_positions(2, (0, 0), None);
        assert_eq!(chunks.len(), 25);
        assert!(chunks.contains(&(-2, -2)));
        assert!(chunks.contains(&(2, 2)));
    }

    #[test]
    fn view_distance_1_void_is_3x3() {
        assert_eq!(chunk_positions(1, (0, 0), None).len(), 9);
    }

    #[test]
    fn separated_spawn_and_schematic_do_not_fill_the_gap() {
        let chunks = chunk_positions(2, (10_000, 10_000), Some((0, 0, 0, 0)));

        assert_eq!(chunks.len(), 50);
        assert!(chunks.contains(&(0, 0)));
        assert!(chunks.contains(&(10_000, 10_000)));
        assert!(!chunks.contains(&(5_000, 5_000)));
    }
}
