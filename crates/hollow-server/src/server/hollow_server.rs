// SPDX-License-Identifier: GPL-3.0-only

//! Server bootstrap: tokio runtime, accept loop, keep-alive ticker, graceful shutdown.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::{TcpListener, TcpSocket};
use tokio::sync::{Notify, Semaphore, watch};
use tokio::task::JoinSet;

use crate::configuration::HollowConfig;
use crate::connection::PacketSnapshots;
use crate::connection::pipeline;
use crate::server::{Connections, command_manager, log};
use uuid::Uuid;

pub struct HollowServer {
    pub config: HollowConfig,
    pub(crate) skins: Option<crate::skins::SkinLookup>,
    pub snapshots: PacketSnapshots,
    pub connections: Connections,
    pub shutdown: Notify,
    pub(crate) connection_shutdown: watch::Sender<bool>,
    /// Shared 26.2+ login session id (one per process).
    pub session_id: Uuid,
    /// Serializes tab-team name assignment so two joiners cannot share a name.
    pub tab_lock: Mutex<()>,
    pub(crate) peer_lifecycle: Mutex<()>,
    pub(crate) pending_sessions: Arc<Semaphore>,
    /// Parsed TAB sort types (from `scoreboard_teams` settings).
    pub tab_teams: crate::play::tab_sort::ScoreboardTeams,
    next_visible_eid: AtomicI32,
}

impl HollowServer {
    pub fn request_shutdown(&self) {
        self.shutdown.notify_one();
    }

    /// Unique entity id for a remote player model. Stays in `10_000..i32::MAX`
    /// so it never wraps into the local player, NPC, or hologram ranges.
    pub fn next_visible_eid(&self) -> i32 {
        let mut cur = self.next_visible_eid.load(Ordering::Relaxed);
        loop {
            let next = if !(10_000..i32::MAX - 1).contains(&cur) {
                10_000
            } else {
                cur + 1
            };
            match self.next_visible_eid.compare_exchange_weak(
                cur,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return cur,
                Err(actual) => cur = actual,
            }
        }
    }
}

pub async fn run(config: HollowConfig) -> std::io::Result<()> {
    log::set_level(config.debug_level);
    log::set_file(config.log_file.as_deref());
    log::info("Starting server...");

    let snapshots = PacketSnapshots::init(&config);
    let connections = Connections::new(config.log_players_ip);
    let skins = (config.fetch_player_skins && config.info_forwarding.is_none())
        .then(crate::skins::SkinLookup::new);

    let address = config.address;
    let tab_teams = crate::play::tab_sort::ScoreboardTeams::from_settings(&config.scoreboard_teams);
    let server = Arc::new(HollowServer {
        config,
        skins,
        snapshots,
        connections,
        shutdown: Notify::new(),
        connection_shutdown: watch::channel(false).0,
        tab_lock: Mutex::new(()),
        peer_lifecycle: Mutex::new(()),
        pending_sessions: Arc::new(Semaphore::new(4096)),
        tab_teams,
        next_visible_eid: AtomicI32::new(10_000),
        session_id: Uuid::new_v4(),
    });

    let listener = bind_listener(address)?;
    let mut periodic_tasks = JoinSet::new();

    // Keep-alive broadcast (vanilla default 15s; configurable).
    // Legacy <= 1.7.6 clients time out aggressively (and Netty 1.7.2-1.7.6 expects
    // frequent keep-alives to keep the read idle timer alive), so they get a 2s tick
    // whenever the main interval is longer than 2s.
    {
        let main_server = server.clone();
        let secs = server.config.keep_alive_interval.max(1);
        let split_legacy = secs > 2;
        periodic_tasks.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(secs));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let timed_out = &main_server.config.messages.timed_out;
                for shared in main_server.connections.all_shared_arc().iter() {
                    if split_legacy
                        && shared
                            .version()
                            .less_or_equal(hollow_protocol::registry::Version::V1_7_6)
                    {
                        continue;
                    }
                    shared.send_keep_alive(timed_out);
                }
            }
        });
        if split_legacy {
            let legacy_server = server.clone();
            periodic_tasks.spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(2));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    interval.tick().await;
                    let timed_out = &legacy_server.config.messages.timed_out;
                    for shared in legacy_server.connections.all_shared_arc().iter() {
                        if shared
                            .version()
                            .less_or_equal(hollow_protocol::registry::Version::V1_7_6)
                        {
                            shared.send_keep_alive(timed_out);
                        }
                    }
                }
            });
        }
    }

    if server.config.scoreboard.enable && server.config.scoreboard.refresh_seconds > 0 {
        let server = server.clone();
        let secs = server.config.scoreboard.refresh_seconds.max(1);
        periodic_tasks.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(secs));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                for shared in server.connections.all_shared_arc().iter() {
                    crate::play::scoreboard::refresh_shared(&server, shared);
                }
            }
        });
    }

    log::info(format!("Server started on {address}"));
    log::info(format!(
        "join-trace: debugLevel={} npcs={} holograms={} menus={} scoreboard={} boards={}",
        server.config.debug_level,
        server.config.npcs.len(),
        server.config.holograms.len(),
        server.config.menus.len(),
        server.config.scoreboard.enable,
        server.config.scoreboard.boards.len()
    ));

    command_manager::start(server.clone());

    // Build the shutdown future once; recreating it inside the accept loop would
    // re-register OS signal handlers on every accepted connection.
    let shutdown = shutdown_signal(&server);
    tokio::pin!(shutdown);

    let mut next_id: u64 = 0;
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
            accept = listener.accept() => {
                match accept {
                    Ok((stream, peer)) => {
                        let Ok(admission) = server.pending_sessions.clone().try_acquire_owned()
                        else {
                            drop(stream);
                            continue;
                        };
                        next_id += 1;
                        let id = next_id;
                        let server = server.clone();
                        tasks.spawn(pipeline::handle_connection_with_permit(
                            stream,
                            peer.to_string(),
                            id,
                            server,
                            admission,
                        ));
                    }
                    Err(e) => {
                        log::error(format!("Accept error: {e}"));
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                }
            }
            _ = tasks.join_next(), if !tasks.is_empty() => {}
            _ = &mut shutdown => {
                log::info("Stopping server...");
                break;
            }
        }
    }

    drop(listener);
    server.connection_shutdown.send_replace(true);
    periodic_tasks.abort_all();
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while tasks.join_next().await.is_some() {}
        while periodic_tasks.join_next().await.is_some() {}
    })
    .await;
    log::info("Server stopped, Goodbye!");
    log::shutdown_file();
    Ok(())
}

/// Bind a listener with an enlarged accept backlog. A bigger backlog lets bursts of
/// simultaneous connections (join/bot floods) queue in the kernel instead of having
/// their SYNs dropped and retransmitted after the OS timeout — the dominant source
/// of connect-latency under load. (tokio's `TcpListener::bind` defaults to 1024;
/// the kernel still clamps to its own maximum, e.g. `net.core.somaxconn` on Linux.)
fn bind_listener(address: SocketAddr) -> std::io::Result<TcpListener> {
    const BACKLOG: u32 = 4096;
    let socket = if address.is_ipv6() {
        TcpSocket::new_v6()?
    } else {
        TcpSocket::new_v4()?
    };
    socket.set_reuseaddr(true)?;
    socket.bind(address)?;
    socket.listen(BACKLOG)
}

async fn shutdown_signal(server: &Arc<HollowServer>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = term.recv() => {},
            _ = server.shutdown.notified() => {},
        }
    }
    #[cfg(not(unix))]
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = server.shutdown.notified() => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use crab_nbt::{Nbt, NbtCompound, NbtTag};
    use hollow_data::{ClickAction, JoinItem, Menu, Scoreboard};
    use hollow_protocol::ByteMessage;
    use hollow_protocol::registry::{PacketKind, State, Version, registry};
    use tokio::sync::{Notify, Semaphore, watch};

    use super::HollowServer;
    use crate::configuration::HollowConfig;
    use crate::connection::{
        ClientConnection, ConnShared, GameProfile, PacketSnapshots, PlayerPose,
    };
    use crate::play::{scoreboard, tab_sort::ScoreboardTeams};
    use crate::server::Connections;
    use uuid::Uuid;

    fn test_config() -> HollowConfig {
        let config_path = std::env::temp_dir()
            .join(format!("hollow-scoreboard-regression-{}", Uuid::new_v4()))
            .join("config.yml");
        let mut config =
            HollowConfig::load_readonly(&config_path, &[]).expect("embedded config must load");
        config.scoreboard.enable = true;
        config.scoreboard.hidden_by_default = false;
        config.scoreboard.boards = vec![Scoreboard {
            id: "test".into(),
            title: "Test".into(),
            display_condition: String::new(),
            lines: vec!["line".into()],
        }];
        config
    }

    fn test_connection(config: HollowConfig) -> ClientConnection {
        let snapshots = PacketSnapshots::init(&config);
        let tab_teams = ScoreboardTeams::from_settings(&config.scoreboard_teams);
        let server = Arc::new(HollowServer {
            config,
            skins: None,
            snapshots,
            connections: Connections::new(false),
            shutdown: Notify::new(),
            connection_shutdown: watch::channel(false).0,
            session_id: Uuid::new_v4(),
            tab_lock: Mutex::new(()),
            peer_lifecycle: Mutex::new(()),
            pending_sessions: Arc::new(Semaphore::new(4)),
            tab_teams,
            next_visible_eid: AtomicI32::new(10_000),
        });
        let flight_speed = server.config.player.flying_speed.to_bits();
        let flying = server.config.player.flying || server.config.player.game_mode == 3;
        let can_fly = server.config.player.allow_flight || server.config.player.game_mode == 3;
        let shared = Arc::new(ConnShared {
            id: 1,
            outbound: Default::default(),
            closed: Notify::new(),
            encode_state: Mutex::new(State::Play),
            decode_state: Mutex::new(State::Play),
            version: Mutex::new(Version::V26_2),
            address: Mutex::new("127.0.0.1:25565".into()),
            game_profile: Mutex::new(GameProfile::default()),
            velocity_login_message_id: Mutex::new(-1),
            active: AtomicBool::new(true),
            compression_threshold: AtomicI32::new(-1),
            compression_level: AtomicU32::new(6),
            open_menu: Mutex::new(None),
            last_keep_alive_id: AtomicI64::new(0),
            last_keep_alive_sent_ms: AtomicI64::new(0),
            missed_keep_alives: std::sync::atomic::AtomicU8::new(0),
            last_void_tp_ms: AtomicI64::new(0),
            ping_ms: AtomicI32::new(0),
            status_requested: AtomicBool::new(false),
            flying: AtomicBool::new(flying),
            can_fly: AtomicBool::new(can_fly),
            flying_speed: AtomicU32::new(flight_speed),
            luckperms_last_ts: AtomicI64::new(0),
            placeholders_last_ts: AtomicI64::new(0),
            tab_team: Mutex::new(None),
            visible_eid: 10_000,
            visible_pose: Mutex::new(crate::play::world::visibility::VisiblePose::new(
                PlayerPose::new(0.5, 64.0, 0.5, 0.0, 0.0),
            )),
            held_hotbar: AtomicI32::new(0),
            picked_hotbar: Mutex::new(None),
            scoreboard: Mutex::new(scoreboard::SidebarState::default()),
            configuration_sent: AtomicBool::new(false),
            configuration_finishing: AtomicBool::new(false),
            play_ready: AtomicBool::new(false),
        });
        ClientConnection { shared, server }
    }

    #[test]
    fn dropping_an_unlocked_join_item_does_not_restore_it() {
        let mut config = test_config();
        config.join_items.enable = true;
        config.join_items.locked = false;
        config.join_items.items = vec![compass_join_item()];
        let connection = test_connection(config);

        crate::play::on_dig(&connection, 4);

        assert!(connection.shared.outbound.try_recv().is_none());
    }

    #[test]
    fn using_an_unrelated_item_does_not_resend_the_inventory() {
        let mut config = test_config();
        config.join_items.enable = true;
        config.join_items.locked = true;
        config.join_items.items = vec![compass_join_item()];
        let connection = test_connection(config);
        crate::play::on_held_item(&connection, 1);

        crate::play::on_use_item(&connection);

        assert!(connection.shared.outbound.try_recv().is_none());
    }

    #[test]
    fn locked_menu_click_preserves_a_picked_block_until_it_is_dropped() {
        let path = std::env::temp_dir().join(format!("hollow-pick-test-{}.schem", Uuid::new_v4()));
        let schematic = Nbt {
            name: "Schematic".into(),
            root_tag: NbtCompound {
                child_tags: vec![
                    ("Width".into(), NbtTag::Short(1)),
                    ("Height".into(), NbtTag::Short(1)),
                    ("Length".into(), NbtTag::Short(1)),
                    (
                        "Palette".into(),
                        NbtTag::Compound(NbtCompound {
                            child_tags: vec![("minecraft:oak_log".into(), NbtTag::Int(0))],
                        }),
                    ),
                    (
                        "BlockData".into(),
                        NbtTag::ByteArray(bytes::Bytes::from_static(&[0])),
                    ),
                ],
            },
        };
        std::fs::write(&path, schematic.write()).unwrap();
        let mut config = test_config();
        config.world.schematic_path = Some(path.clone());
        config.world.pick_items = true;
        config.player.game_mode = 1;
        config.join_items.enable = true;
        config.join_items.locked = true;
        let mut join_item = compass_join_item();
        join_item.name.clear();
        config.join_items.items = vec![join_item];
        config.menus.insert(
            "menu".into(),
            Menu {
                id: "menu".into(),
                title: "Test".into(),
                size: 9,
                items: Default::default(),
            },
        );
        let connection = test_connection(config);
        std::fs::remove_file(path).unwrap();
        connection.update_version(Version::V26_3);
        *connection.shared.visible_pose.lock().unwrap() =
            crate::play::world::visibility::VisiblePose::new(PlayerPose::new(
                0.5, 0.0, 0.5, 0.0, 0.0,
            ));
        crate::play::on_held_item(&connection, 1);
        crate::play::world::pick_item::handle(&connection, 0, 0, 0);
        let mut pick = next_inventory_packet(&connection, 0x6E);
        assert_eq!(pick.read_var_int().unwrap(), 1, "picked hotbar slot");
        assert_eq!(pick.read_var_int().unwrap(), 1, "picked stack count");
        let picked_id = pick.read_var_int().unwrap();
        assert_eq!(
            Some(picked_id),
            hollow_world::known_item_id("oak_log", Version::V26_3)
        );

        crate::play::world::menu::open(&connection, "menu", &connection.placeholders());
        connection.shared.outbound.try_recv().unwrap(); // open screen
        connection.shared.outbound.try_recv().unwrap(); // menu contents
        crate::play::on_click_window(&connection, 1, 36);
        let mut menu = next_inventory_packet(&connection, 0x12);
        assert_eq!(menu.read_var_int().unwrap(), 1, "active chest menu");
        menu.read_var_int().unwrap(); // state id
        assert_eq!(menu.read_var_int().unwrap(), 9, "chest slot count");
        assert_eq!(menu.read_bytes(9).unwrap(), vec![0; 9]);
        assert_eq!(
            menu.read_var_int().unwrap(),
            0,
            "active cursor must be empty"
        );
        let mut player = player_inventory_after_join_slot(&connection);
        assert_eq!(player.read_var_int().unwrap(), 1, "picked stack count");
        assert_eq!(player.read_var_int().unwrap(), picked_id, "picked stack ID");

        crate::play::on_click_window(&connection, 1, 37);
        next_inventory_packet(&connection, 0x12); // menu contents and empty cursor
        let mut player = player_inventory_after_join_slot(&connection);
        assert_eq!(
            player.read_var_int().unwrap(),
            1,
            "picked stack cannot move to the cursor"
        );
        assert_eq!(player.read_var_int().unwrap(), picked_id);

        crate::play::on_close_window(&connection, 1);
        crate::play::on_dig(&connection, 4);
        assert!(connection.shared.outbound.try_recv().is_none());
        crate::play::on_click_window(&connection, 0, 36);
        let mut player = player_inventory_after_join_slot(&connection);
        assert_eq!(
            player.read_var_int().unwrap(),
            0,
            "dropped stack must stay gone"
        );

        crate::play::world::pick_item::handle(&connection, 0, 0, 0);
        next_inventory_packet(&connection, 0x6E);
        crate::play::world::menu::open(&connection, "menu", &connection.placeholders());
        connection.shared.outbound.try_recv().unwrap(); // open screen
        connection.shared.outbound.try_recv().unwrap(); // menu contents

        let mut throw = ByteMessage::new();
        throw.write_var_int(1); // window
        throw.write_var_int(1); // state
        throw.write_i16(37); // second hotbar slot under a 9-slot menu
        throw.write_i8(0); // throw one
        throw.write_var_int(4); // click mode THROW
        let inbound =
            crate::packets::decode_inbound(PacketKind::ClickWindow, &mut throw, Version::V26_3)
                .unwrap();
        crate::connection::packet_handler::handle(&connection, inbound);

        next_inventory_packet(&connection, 0x12); // menu contents
        assert!(connection.shared.outbound.try_recv().is_none());
        crate::play::on_click_window(&connection, 1, 36);
        next_inventory_packet(&connection, 0x12); // menu contents
        let mut player = player_inventory_after_join_slot(&connection);
        assert_eq!(
            player.read_var_int().unwrap(),
            0,
            "Q in a chest must also discard the picked item"
        );
    }

    fn next_inventory_packet(connection: &ClientConnection, id: i32) -> ByteMessage {
        let bytes = connection.shared.outbound.try_recv().unwrap();
        let mut packet = ByteMessage::from_bytes(&bytes);
        packet.read_var_int().unwrap(); // frame length
        assert_eq!(packet.read_var_int().unwrap(), id);
        packet
    }

    fn player_inventory_after_join_slot(connection: &ClientConnection) -> ByteMessage {
        let mut player = next_inventory_packet(connection, 0x12);
        assert_eq!(player.read_var_int().unwrap(), 0, "player inventory");
        player.read_var_int().unwrap(); // state id
        assert_eq!(player.read_var_int().unwrap(), 46);
        assert_eq!(player.read_bytes(36).unwrap(), vec![0; 36]);
        assert_eq!(player.read_var_int().unwrap(), 1, "compass stack count");
        assert_eq!(
            Some(player.read_var_int().unwrap()),
            hollow_world::known_item_id("compass", Version::V26_3)
        );
        assert_eq!(player.read_var_int().unwrap(), 0, "added components");
        assert_eq!(player.read_var_int().unwrap(), 0, "removed components");
        player
    }

    fn compass_join_item() -> JoinItem {
        JoinItem {
            slot: 0,
            material: "compass".into(),
            name: "Servers".into(),
            lore: Vec::new(),
            amount: 1,
            on_click: ClickAction::None,
        }
    }

    #[test]
    fn configuration_finishes_only_after_pending_keep_alive_is_acknowledged() {
        let connection = test_connection(test_config());
        let shared = &connection.shared;
        connection.update_state(State::Configuration);

        shared.send_keep_alive(&connection.server.config.messages.timed_out);
        let id = shared
            .last_keep_alive_id
            .load(std::sync::atomic::Ordering::Relaxed);
        assert!(shared.outbound.try_recv().is_some());

        connection.on_known_packs_received(&[]);
        assert!(!shared.configuration_in_progress());
        assert!(shared.outbound.try_recv().is_some(), "registry snapshot");
        assert!(
            shared.outbound.try_recv().is_none(),
            "finish must wait for the reply"
        );
        shared.send_keep_alive(&connection.server.config.messages.timed_out);
        connection.on_keep_alive_received(id.wrapping_add(1));
        assert!(shared.outbound.try_recv().is_none());

        connection.on_keep_alive_received(id);
        assert_eq!(shared.outbound.try_recv().unwrap().as_ref(), &[1, 3]);
        assert!(
            shared
                .configuration_sent
                .load(std::sync::atomic::Ordering::Relaxed)
        );
    }

    #[test]
    fn scoreboard_join_returns_when_sidebar_is_enabled() {
        let connection = test_connection(test_config());
        let shared = connection.shared.clone();
        let server = connection.server.clone();
        let (finished_tx, finished_rx) = mpsc::channel();

        std::thread::spawn(move || {
            scoreboard::on_play_join(&connection);
            let _ = finished_tx.send(());
        });

        assert!(
            finished_rx.recv_timeout(Duration::from_secs(1)).is_ok(),
            "scoreboard join must complete while rendering"
        );
        assert!(shared.scoreboard.lock().unwrap().has_board());
        let packet_ids: HashSet<_> = std::iter::from_fn(|| shared.outbound.try_recv())
            .filter_map(|packet| {
                let mut message = ByteMessage::from_bytes(&packet);
                let _frame_length = message.read_var_int().ok()?;
                message.read_var_int().ok()
            })
            .collect();
        assert!(packet_ids.contains(&0x6A), "objective packet was not sent");
        assert!(packet_ids.contains(&0x62), "display packet was not sent");
        scoreboard::refresh_shared(&server, &shared);
        assert!(
            shared.outbound.try_recv().is_none(),
            "unchanged sidebar was sent"
        );
    }

    #[test]
    fn play_join_reuses_a_framed_header_without_reordering_packets() {
        let first = test_connection(test_config());
        let mut second = test_connection(test_config());
        second.server = Arc::clone(&first.server);

        first.spawn_player();
        second.spawn_player();
        let first_header = first.shared.outbound.try_recv().unwrap();
        let second_header = second.shared.outbound.try_recv().unwrap();
        assert_eq!(first_header.as_ptr(), second_header.as_ptr());

        let play = registry()
            .client_registry(State::Play, Version::V26_2)
            .unwrap();
        let mut batch = ByteMessage::from_bytes(&first_header);
        for kind in [
            PacketKind::JoinGame,
            PacketKind::PlayerAbilities,
            PacketKind::SpawnPosition,
        ] {
            let len = batch.read_var_int().unwrap() as usize;
            let mut body = ByteMessage::from_bytes(batch.read_slice(len).unwrap());
            assert_eq!(body.read_var_int().ok(), play.get_id(kind));
        }
        assert_eq!(batch.readable_bytes(), 0);
    }

    #[test]
    fn spawn_center_chunk_follows_configured_spawn() {
        let mut config = test_config();
        config.scoreboard.enable = false;
        config.spawn.x = 33.5;
        config.spawn.z = -16.5;
        let connection = test_connection(config);

        connection.spawn_player();

        let mut center = None;
        let mut chunks = HashSet::new();
        while let Some(packet) = connection.shared.outbound.try_recv() {
            let mut batch = ByteMessage::from_bytes(&packet);
            while let Ok(frame_length) = batch.read_var_int() {
                let frame = batch.read_slice(frame_length as usize).unwrap();
                let mut message = ByteMessage::from_bytes(frame);
                match message.read_var_int().ok() {
                    Some(0x5E) => {
                        center = match (message.read_var_int(), message.read_var_int()) {
                            (Ok(x), Ok(z)) => Some((x, z)),
                            _ => None,
                        };
                    }
                    Some(0x2D) => {
                        if let (Ok(x), Ok(z)) = (message.read_i32(), message.read_i32()) {
                            chunks.insert((x, z));
                        }
                    }
                    _ => {}
                }
            }
        }

        let expected_chunks: HashSet<_> = (0..=4)
            .flat_map(|x| (-4..=0).map(move |z| (x, z)))
            .collect();
        assert_eq!(center, Some((2, -2)));
        assert_eq!(chunks, expected_chunks);
    }

    #[tokio::test]
    async fn idle_connection_closes_at_read_deadline() {
        use tokio::io::AsyncReadExt;
        use tokio::net::{TcpListener, TcpStream};

        let mut config = test_config();
        config.read_timeout = 30;
        let connection = test_connection(config);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server_stream, peer) = listener.accept().await.unwrap();
        let server = tokio::spawn(crate::connection::pipeline::handle_connection(
            server_stream,
            peer.to_string(),
            2,
            connection.server,
        ));
        let eof = tokio::time::timeout(Duration::from_secs(1), client.read_u8())
            .await
            .expect("silent clients must be closed");
        assert_eq!(eof.unwrap_err().kind(), std::io::ErrorKind::UnexpectedEof);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn stopping_server_closes_connections_without_read_deadlines() {
        use tokio::io::AsyncReadExt;
        use tokio::net::{TcpListener, TcpStream};

        let mut config = test_config();
        config.read_timeout = 0;
        let connection = test_connection(config);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server_stream, peer) = listener.accept().await.unwrap();
        let task = tokio::spawn(crate::connection::pipeline::handle_connection(
            server_stream,
            peer.to_string(),
            2,
            connection.server.clone(),
        ));
        connection.server.connection_shutdown.send_replace(true);
        let eof = tokio::time::timeout(Duration::from_secs(1), client.read_u8())
            .await
            .expect("shutdown must not wait for the client to send a packet");
        assert_eq!(eof.unwrap_err().kind(), std::io::ErrorKind::UnexpectedEof);
        task.await.unwrap();
    }

    #[test]
    fn repeated_profile_registration_cannot_remove_the_existing_session() {
        let first = test_connection(test_config());
        let duplicate = test_connection(test_config());
        let duplicate = ClientConnection {
            shared: duplicate.shared,
            server: first.server.clone(),
        };
        let uuid = Uuid::new_v4();
        first.shared.game_profile.lock().unwrap().uuid = Some(uuid);
        duplicate.shared.game_profile.lock().unwrap().uuid = Some(uuid);
        let roster = &first.server.connections;
        assert!(roster.add_connection(&first).is_ok());
        assert!(roster.add_connection(&duplicate).is_err());
        assert!(!roster.remove_connection(&duplicate));
        assert_eq!(roster.count(), 1);
        assert!(roster.remove_connection(&first));
        assert_eq!(roster.count(), 0);
    }
}
