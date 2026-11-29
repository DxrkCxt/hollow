// SPDX-License-Identifier: GPL-3.0-only

use std::future::poll_fn;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bytes::{Buf, Bytes, BytesMut};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{ReadHalf, WriteHalf};
use tokio::sync::{Notify, OwnedSemaphorePermit};

use crate::packets::decode_inbound;
use crate::server::HollowServer;
use crate::server::log;
use crate::skins::SkinLookup;
use hollow_protocol::{ByteMessage, byte_message::peek_var_int, compression};
use hollow_protocol::{
    Inbound,
    registry::{State, registry},
};

use super::client_connection::{ClientConnection, ConnShared, red_text};
use super::game_profile::GameProfile;
use super::outbound::OutboundMailbox;
use super::packet_handler;
use super::packet_snapshots::PacketSnapshots;
use super::traffic::TrafficLimiter;

const HARD_FRAME_CAP: i32 = 16 * 1024 * 1024;

const WRITE_BATCH: usize = 8;
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

fn try_read_frame(buf: &mut BytesMut, cap: i32) -> io::Result<Option<BytesMut>> {
    let Some((length, prefix)) = peek_var_int(buf).map_err(io::Error::other)? else {
        return Ok(None);
    };
    if length <= 0 || length > cap {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid packet length",
        ));
    }
    let length = length as usize;
    if buf.len() < prefix + length {
        return Ok(None);
    }
    buf.advance(prefix);
    Ok(Some(buf.split_to(length)))
}

fn decode_frame(
    conn: &ClientConnection,
    frame: BytesMut,
    cap: i32,
    limiter: &mut Option<TrafficLimiter>,
) -> Option<Inbound> {
    let wire_len = frame.len() as i32;
    let threshold = conn.shared.compression_threshold.load(Ordering::Relaxed);
    let frame = if threshold >= 0 {
        match compression::unwrap_frame(frame, cap) {
            Ok(body) => {
                if let Some(limiter) = limiter.as_mut()
                    && let Err(reason) = limiter.check_inflated(wire_len, body.len() as i32)
                {
                    if log::is_debug() {
                        log::debug(format!("Closed {} due to {reason}", conn.shared.address()));
                    }
                    conn.shared.close();
                    return None;
                }
                body
            }
            Err(_) => {
                conn.shared.close();
                return None;
            }
        }
    } else {
        frame
    };
    // Wrap the owned frame directly — no second copy of the inbound bytes.
    let mut msg = ByteMessage::from_buf(frame);
    let version = conn.version();
    let state = conn.state();

    let id = msg.read_var_int().ok()?;
    let reg = registry().server_registry(state, version)?;
    let kind = match reg.get_kind(id) {
        Some(k) => k,
        None => {
            // Unregistered ids (e.g. client movement packets in Play, or attacker spam)
            // hit this every time; only build the message when debug logging is on.
            if log::is_debug() {
                log::debug(format!(
                    "in undefined 0x{id:X} [{version:?}|{}] body={}",
                    state.name(),
                    msg.as_read_slice().len()
                ));
            }
            return None;
        }
    };
    if log::is_debug() {
        log::debug(format!(
            "in {} [{:?}|{}] 0x{id:X} body={}",
            kind.class_name(),
            version,
            state.name(),
            msg.as_read_slice().len()
        ));
    }
    match decode_inbound(kind, &mut msg, version) {
        Ok(inbound) => Some(inbound),
        Err(e) => {
            if log::is_debug() {
                log::debug(format!("Cannot decode packet 0x{id:X}: {e}"));
            }
            None
        }
    }
}

async fn process_frame(
    conn: &ClientConnection,
    frame: BytesMut,
    cap: i32,
    limiter: &mut Option<TrafficLimiter>,
) {
    let Some(inbound) = decode_frame(conn, frame, cap, limiter) else {
        return;
    };
    let spawn = match (inbound, &conn.server.skins) {
        (Inbound::LoginStart { username, .. }, Some(skins))
            if conn.shared.encode_state() == State::Login
                && conn.shared.uuid().is_none()
                && (conn.server.config.max_players <= 0
                    || conn.server.connections.count()
                        < conn.server.config.max_players as usize) =>
        {
            Box::pin(login_with_skin(conn, skins, username)).await
        }
        (inbound, _) => packet_handler::handle(conn, inbound),
    };
    if !spawn {
        return;
    }
    let version = conn.version();
    if conn.server.snapshots.needs_schematic(version)
        && let Err(error) =
            Box::pin(PacketSnapshots::prepare_schematic(&conn.server, version)).await
    {
        log::error(format!("Failed to prepare schematic packets: {error}"));
        conn.disconnect(red_text("Could not prepare the world"));
        return;
    }
    conn.spawn_player();
}

async fn login_with_skin(conn: &ClientConnection, skins: &SkinLookup, username: String) -> bool {
    if let Some(property) = skins.lookup(&username).await {
        conn.shared
            .game_profile
            .lock()
            .unwrap()
            .properties
            .push(property);
    }
    packet_handler::handle_login_start(conn, username)
}

async fn write_loop(mut stream: WriteHalf<'_>, outbound: &OutboundMailbox) -> io::Result<()> {
    loop {
        let mut batch: [Bytes; WRITE_BATCH] = std::array::from_fn(|_| Bytes::new());
        let Some((len, charge)) = outbound.recv_batch(&mut batch).await else {
            return stream.shutdown().await;
        };

        let result = write_batch(&mut stream, &mut batch[..len]).await;
        drop(batch);
        outbound.written(charge);
        result?;
    }
}

async fn write_batch(
    stream: &mut (impl AsyncWrite + Unpin),
    batch: &mut [Bytes],
) -> io::Result<()> {
    let mut cursor = 0;
    while cursor < batch.len() {
        // Keep only the frame cursors when a socket stalls. A vectored write
        // borrows pointers made on the stack for the duration of this poll.
        let write = poll_fn(|cx| {
            let stream = Pin::new(&mut *stream);
            let remaining = &batch[cursor..];
            if let [single] = remaining {
                return stream.poll_write(cx, single);
            }
            let mut slices = std::array::from_fn::<_, WRITE_BATCH, _>(|_| IoSlice::new(&[]));
            for (slice, frame) in slices.iter_mut().zip(remaining.iter()) {
                *slice = IoSlice::new(frame);
            }
            stream.poll_write_vectored(cx, &slices[..remaining.len()])
        });
        let mut written = tokio::time::timeout(WRITE_TIMEOUT, write).await??;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        while let Some(first) = batch.get_mut(cursor) {
            if written < first.len() {
                first.advance(written);
                break;
            }
            written -= first.len();
            *first = Bytes::new();
            cursor += 1;
        }
    }
    Ok(())
}

/// Handle one accepted connection for its whole lifetime.
pub async fn handle_connection(
    stream: TcpStream,
    peer: String,
    id: u64,
    server: Arc<HollowServer>,
) {
    let Ok(admission) = server.pending_sessions.clone().try_acquire_owned() else {
        return;
    };
    handle_connection_with_permit(stream, peer, id, server, admission).await;
}

/// Handle an already-admitted connection (permit acquired before task spawn).
pub async fn handle_connection_with_permit(
    mut stream: TcpStream,
    peer: String,
    id: u64,
    server: Arc<HollowServer>,
    admission: OwnedSemaphorePermit,
) {
    let mut shutdown = server.connection_shutdown.subscribe();
    let _ = stream.set_nodelay(true);
    let shared = Arc::new(ConnShared {
        id,
        outbound: OutboundMailbox::default(),
        closed: Notify::new(),
        encode_state: std::sync::Mutex::new(State::Handshaking),
        decode_state: std::sync::Mutex::new(State::Handshaking),
        version: std::sync::Mutex::new(hollow_protocol::registry::Version::min()),
        address: std::sync::Mutex::new(peer),
        game_profile: std::sync::Mutex::new(GameProfile::default()),
        velocity_login_message_id: std::sync::Mutex::new(-1),
        active: std::sync::atomic::AtomicBool::new(true),
        compression_threshold: std::sync::atomic::AtomicI32::new(-1),
        compression_level: std::sync::atomic::AtomicU32::new(server.config.compression_level),
        open_menu: std::sync::Mutex::new(None),
        last_keep_alive_id: std::sync::atomic::AtomicI64::new(0),
        last_keep_alive_sent_ms: std::sync::atomic::AtomicI64::new(0),
        missed_keep_alives: std::sync::atomic::AtomicU8::new(0),
        last_void_tp_ms: std::sync::atomic::AtomicI64::new(0),
        ping_ms: std::sync::atomic::AtomicI32::new(0),
        status_requested: std::sync::atomic::AtomicBool::new(false),
        flying: std::sync::atomic::AtomicBool::new(
            server.config.player.flying || server.config.player.game_mode == 3,
        ),
        can_fly: std::sync::atomic::AtomicBool::new(
            server.config.player.allow_flight || server.config.player.game_mode == 3,
        ),
        flying_speed: std::sync::atomic::AtomicU32::new(
            server.config.player.flying_speed.to_bits(),
        ),
        luckperms_last_ts: std::sync::atomic::AtomicI64::new(0),
        placeholders_last_ts: std::sync::atomic::AtomicI64::new(0),
        tab_team: std::sync::Mutex::new(None),
        visible_eid: server.next_visible_eid(),
        visible_pose: std::sync::Mutex::new(crate::play::world::visibility::VisiblePose::new(
            crate::connection::PlayerPose::new(
                server.config.spawn.x,
                server.config.spawn.y,
                server.config.spawn.z,
                server.config.spawn.yaw,
                server.config.spawn.pitch,
            ),
        )),
        held_hotbar: std::sync::atomic::AtomicI32::new(0),
        picked_hotbar: std::sync::Mutex::new(None),
        scoreboard: std::sync::Mutex::new(crate::play::scoreboard::SidebarState::default()),
        configuration_sent: std::sync::atomic::AtomicBool::new(false),
        configuration_finishing: std::sync::atomic::AtomicBool::new(false),
        play_ready: std::sync::atomic::AtomicBool::new(false),
    });

    let conn = ClientConnection {
        shared: shared.clone(),
        server: server.clone(),
    };

    let read_timeout = (server.config.read_timeout > 0)
        .then(|| Duration::from_millis(server.config.read_timeout as u64));
    let traffic = &server.config.traffic;
    let mut limiter = traffic.enable.then(|| {
        TrafficLimiter::new(
            traffic.max_packet_size,
            traffic.interval,
            traffic.max_packet_rate,
            traffic.max_packet_bytes_rate,
        )
    });
    let cap = if traffic.enable && traffic.max_packet_size > 0 {
        HARD_FRAME_CAP.min(traffic.max_packet_size)
    } else {
        HARD_FRAME_CAP
    };

    let (reader, writer) = stream.split();
    let write = write_loop(writer, &shared.outbound);
    tokio::pin!(write);
    let finish_writes = tokio::select! {
        _ = read_loop(reader, &conn, read_timeout, cap, &mut limiter, admission) => true,
        _ = shared.closed.notified() => true,
        _ = shutdown.wait_for(|stopping| *stopping) => true,
        _ = &mut write => false,
    };
    shared.close();

    if shared.play_ready.load(Ordering::Acquire) && !*shutdown.borrow() {
        let _peers = server.peer_lifecycle.lock().unwrap();
        crate::play::on_leave(&conn);
        server.connections.remove_connection(&conn);
    } else {
        server.connections.remove_connection(&conn);
    }

    if finish_writes {
        let _ = tokio::time::timeout(CLOSE_TIMEOUT, write).await;
    }
    shared.outbound.discard();
}

async fn read_frame(
    stream: &mut ReadHalf<'_>,
    buf: &mut BytesMut,
    cap: i32,
) -> io::Result<Option<BytesMut>> {
    loop {
        if let Some(frame) = try_read_frame(buf, cap)? {
            return Ok(Some(frame));
        }
        // Large frames must not leave a large allocation behind for held clients.
        if buf.is_empty() && buf.capacity() > 64 * 1024 {
            *buf = BytesMut::with_capacity(256);
        }
        if stream.read_buf(buf).await? == 0 {
            return Ok(None);
        }
    }
}

async fn read_loop(
    mut stream: ReadHalf<'_>,
    conn: &ClientConnection,
    timeout: Option<Duration>,
    cap: i32,
    limiter: &mut Option<TrafficLimiter>,
    admission: OwnedSemaphorePermit,
) -> io::Result<()> {
    let mut buf = BytesMut::with_capacity(256);
    let mut joining = Some(admission);
    let join_deadline =
        timeout.and_then(|duration| tokio::time::Instant::now().checked_add(duration));
    loop {
        let next = read_frame(&mut stream, &mut buf, cap);
        let frame = match (joining.is_some(), join_deadline, timeout) {
            (true, Some(deadline), _) => tokio::time::timeout_at(deadline, next).await??,
            (_, _, Some(duration)) => tokio::time::timeout(duration, next).await??,
            _ => next.await?,
        };
        let Some(frame) = frame else { return Ok(()) };
        if frame.len() > 64 * 1024 {
            // A split frame may still own the allocation backing a small remaining tail.
            buf = BytesMut::from(buf.as_ref());
        }

        if let Some(limiter) = limiter.as_mut()
            && let Err(reason) = limiter.check(frame.len() as i32)
        {
            if log::is_debug() {
                log::debug(format!("Closed {} due to {reason}", conn.shared.address()));
            }
            return Ok(());
        }
        let handling = process_frame(conn, frame, cap, limiter);
        if let (true, Some(deadline)) = (joining.is_some(), join_deadline) {
            tokio::time::timeout_at(deadline, handling).await?;
        } else {
            handling.await;
        }
        if !conn.shared.is_connected() {
            return Ok(());
        }
        if joining.is_some() && conn.shared.is_play_ready() {
            joining.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn partial_socket_writes_preserve_all_frames_in_order() {
        let (mut writer, mut reader) = tokio::io::duplex(3);
        let mut frames = [
            Bytes::from_static(b"first"),
            Bytes::from_static(b"second"),
            Bytes::from_static(b"third"),
        ];
        let mut received = [0; 16];
        let (write, read) = tokio::join!(
            write_batch(&mut writer, &mut frames),
            reader.read_exact(&mut received),
        );
        write.unwrap();
        read.unwrap();
        assert_eq!(&received, b"firstsecondthird");
        assert!(frames.iter().all(Bytes::is_empty));
    }
}
