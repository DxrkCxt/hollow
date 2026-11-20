// SPDX-License-Identifier: GPL-3.0-only

//! Load benchmark — emulates many players joining the limbo server.
//!
//! Each emulated player performs the full join sequence
//! (handshake -> login -> [configuration] -> play), exactly like a real client,
//! using packet ids resolved from Hollow's registry. It measures the time to the
//! Play Join Game packet and can hold connections in Play, answering keep-alives.
//! Received bytes count complete Minecraft frames read in all phases, including
//! framing and the negotiated compression envelope.
//!
//! Requirements on the target server:
//!   * `infoForwarding.type: NONE` (Velocity/BungeeGuard handshakes can't be forged here)
//!   * default flow targets modern protocols (>= 1.20.2; default 767 = 1.21)
//!
//! Run it (release is important for meaningful numbers):
//!   cargo run --release --example bench -- --players 5000 --concurrency 500
//!   cargo run --release --example bench -- --addr 127.0.0.1:25567 --players 2000 --hold 30
//!
//! Flags:
//!   --addr <host:port>    server address                 (default [::1]:65535)
//!   --players <N>         total players to emulate       (default 1000)
//!   --concurrency <C>     max simultaneous joins (ramp)  (default 256)
//!   --protocol <P>        MC protocol number             (default 767 = 1.21)
//!   --hold <SECS>         keep players in Play this long, echoing keep-alives
//!                         (default 0 = disconnect right after joining)
//!   --name-prefix <S>     username prefix (must stay unique per player; default Bench)
//!   --known-core          echo the server's advertised Known Packs list (default empty)

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::Semaphore;

use hollow::protocol::byte_message::{peek_var_int, put_var_int};
use hollow::protocol::registry::{PacketKind, State, Version, registry};
use hollow::protocol::{ByteMessage, compression};

// ---------------------------------------------------------------------------
// Protocol helpers
// ---------------------------------------------------------------------------

const MAX_FRAME: i32 = 16 * 1024 * 1024;

fn frame(id: i32, body: &[u8], threshold: i32) -> Bytes {
    compression::encode_frame(threshold, 1, |packet| {
        packet.write_var_int(id);
        packet.write_bytes(body);
    })
}

fn invalid_data(error: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

async fn read_length<R: AsyncReadExt + Unpin>(r: &mut R) -> io::Result<(usize, usize)> {
    let mut prefix = [0; 5];
    for i in 0..prefix.len() {
        prefix[i] = r.read_u8().await?;
        if let Some((value, consumed)) = peek_var_int(&prefix[..=i]).map_err(invalid_data)? {
            if (1..=MAX_FRAME).contains(&value) {
                return Ok((value as usize, consumed));
            }
            return Err(invalid_data("packet length out of range"));
        }
    }
    Err(invalid_data("incomplete frame length"))
}

/// Read one length-prefixed packet. Returns (id, body, bytes-read-off-the-wire).
async fn read_packet<R: AsyncReadExt + Unpin>(
    r: &mut R,
    threshold: i32,
) -> io::Result<(i32, ByteMessage, u64)> {
    let (len, prefix) = read_length(r).await?;
    let mut buf = BytesMut::zeroed(len);
    r.read_exact(&mut buf).await?;
    if threshold >= 0 {
        buf = compression::unwrap_frame(buf, MAX_FRAME).map_err(invalid_data)?;
    }
    let mut packet = ByteMessage::from_buf(buf);
    let id = packet.read_var_int().map_err(invalid_data)?;
    Ok((id, packet, (prefix + len) as u64))
}

// ---------------------------------------------------------------------------
// Resolved packet ids (from the crate's own registry)
// ---------------------------------------------------------------------------

struct Ids {
    ver: Version,
    modern: bool,
    // serverbound (we send)
    sb_handshake: i32,
    sb_login_start: i32,
    sb_login_ack: Option<i32>,
    sb_known_packs: Option<i32>,
    sb_finish_config: Option<i32>,
    sb_keep_alive: i32,
    // clientbound (we detect)
    cb_login_success: i32,
    cb_set_compression: Option<i32>,
    cb_known_packs: Option<i32>,
    cb_finish_config: Option<i32>,
    cb_join_game: i32,
    cb_keep_alive: i32,
    config_keep_alive: Option<(i32, i32)>,
}

fn resolve_ids(protocol: i32) -> Result<Ids, String> {
    let ver = Version::of(protocol);
    if !ver.is_supported() {
        return Err(format!(
            "protocol {protocol} maps to unsupported version {ver:?}"
        ));
    }
    let r = registry();
    let sb = |st, k| r.server_registry(st, ver).and_then(|reg| reg.get_id(k));
    let cb = |st, k| r.client_registry(st, ver).and_then(|reg| reg.get_id(k));

    Ok(Ids {
        ver,
        modern: ver.more_or_equal(Version::V1_20_2),
        sb_handshake: sb(State::Handshaking, PacketKind::Handshake)
            .ok_or("no serverbound handshake id")?,
        sb_login_start: sb(State::Login, PacketKind::LoginStart)
            .ok_or("no serverbound login-start id")?,
        sb_login_ack: sb(State::Login, PacketKind::LoginAcknowledged),
        sb_known_packs: sb(State::Configuration, PacketKind::KnownPacks),
        sb_finish_config: sb(State::Configuration, PacketKind::FinishConfiguration),
        sb_keep_alive: sb(State::Play, PacketKind::KeepAlive)
            .ok_or("no serverbound play keep-alive id")?,
        cb_login_success: cb(State::Login, PacketKind::LoginSuccess)
            .ok_or("no clientbound login-success id")?,
        cb_set_compression: cb(State::Login, PacketKind::SetCompression),
        cb_known_packs: cb(State::Configuration, PacketKind::KnownPacks),
        cb_finish_config: cb(State::Configuration, PacketKind::FinishConfiguration),
        cb_join_game: cb(State::Play, PacketKind::JoinGame)
            .ok_or("no clientbound play join-game id")?,
        cb_keep_alive: cb(State::Play, PacketKind::KeepAlive)
            .ok_or("no clientbound play keep-alive id")?,
        config_keep_alive: cb(State::Configuration, PacketKind::KeepAlive)
            .zip(sb(State::Configuration, PacketKind::KeepAlive)),
    })
}

// ---------------------------------------------------------------------------
// Config / shared stats
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Cfg {
    addr: String,
    host: String,
    port: u16,
    players: usize,
    concurrency: usize,
    protocol: i32,
    hold: Duration,
    name_prefix: String,
    known_core: bool,
}

#[derive(Default)]
struct Stats {
    live: AtomicUsize,
    joined_total: AtomicUsize,
    errors: AtomicUsize,
    peak: AtomicUsize,
}

#[derive(Default, Clone)]
struct PlayerOutcome {
    connect_latency: Option<Duration>,
    login_latency: Option<Duration>,
    join_latency: Option<Duration>,
    joined_at: Option<Instant>,
    bytes: u64,
    error: Option<String>,
}

// ---------------------------------------------------------------------------
// One emulated player
// ---------------------------------------------------------------------------

type Reader = BufReader<OwnedReadHalf>;

async fn do_join(
    start: &Instant,
    o: &mut PlayerOutcome,
    cfg: &Cfg,
    ids: &Ids,
    name: &str,
) -> Result<(Reader, OwnedWriteHalf, i32), String> {
    let stream = TcpStream::connect(&cfg.addr)
        .await
        .map_err(|e| format!("connect: {e}"))?;
    o.connect_latency = Some(start.elapsed());
    let _ = stream.set_nodelay(true);
    let (rd, mut wr) = stream.into_split();
    let mut rd = BufReader::new(rd);
    let mut threshold = -1;

    // Handshake (intent = login = 2).
    let mut hb = Vec::new();
    put_var_int(&mut hb, ids.ver.protocol_number());
    put_var_int(&mut hb, cfg.host.len() as i32);
    hb.extend_from_slice(cfg.host.as_bytes());
    hb.extend_from_slice(&cfg.port.to_be_bytes());
    put_var_int(&mut hb, 2);
    wr.write_all(&frame(ids.sb_handshake, &hb, threshold))
        .await
        .map_err(|e| format!("handshake: {e}"))?;

    // Login start: username + uuid (server derives the real offline uuid from the name).
    let mut lb = Vec::new();
    put_var_int(&mut lb, name.len() as i32);
    lb.extend_from_slice(name.as_bytes());
    lb.extend_from_slice(&[0u8; 16]);
    wr.write_all(&frame(ids.sb_login_start, &lb, threshold))
        .await
        .map_err(|e| format!("login-start: {e}"))?;

    // Read until Login Success.
    loop {
        let (id, mut body, w) = read_packet(&mut rd, threshold)
            .await
            .map_err(|e| format!("login-read: {e}"))?;
        o.bytes += w;
        if id == ids.cb_login_success {
            break;
        }
        if Some(id) == ids.cb_set_compression {
            threshold = body
                .read_var_int()
                .map_err(|e| format!("set-compression: {e}"))?;
        }
    }
    o.login_latency = Some(start.elapsed());

    // Configuration phase (1.20.2+): ack, answer known-packs, await finish-config.
    if ids.modern {
        let ack = ids.sb_login_ack.ok_or("missing login-ack id")?;
        wr.write_all(&frame(ack, &[], threshold))
            .await
            .map_err(|e| format!("login-ack: {e}"))?;
        loop {
            let (id, body, w) = read_packet(&mut rd, threshold)
                .await
                .map_err(|e| format!("config-read: {e}"))?;
            o.bytes += w;
            if Some(id) == ids.cb_known_packs {
                let kp = ids.sb_known_packs.ok_or("missing known-packs id")?;
                let response = if cfg.known_core {
                    body.as_read_slice()
                } else {
                    &[0] // empty known-packs list
                };
                wr.write_all(&frame(kp, response, threshold))
                    .await
                    .map_err(|e| format!("known-packs: {e}"))?;
            } else if Some(id) == ids.cb_finish_config {
                let fc = ids.sb_finish_config.ok_or("missing finish-config id")?;
                wr.write_all(&frame(fc, &[], threshold))
                    .await
                    .map_err(|e| format!("finish-config: {e}"))?;
                break;
            } else if let Some((received, response)) = ids.config_keep_alive
                && id == received
            {
                wr.write_all(&frame(response, body.as_read_slice(), threshold))
                    .await
                    .map_err(|e| format!("config-ka-echo: {e}"))?;
            }
        }
    }

    // Join Game marks the measured transition into Play.
    loop {
        let (id, _body, w) = read_packet(&mut rd, threshold)
            .await
            .map_err(|e| format!("play-read: {e}"))?;
        o.bytes += w;
        if id == ids.cb_join_game {
            break;
        }
    }
    let joined_at = Instant::now();
    o.join_latency = Some(joined_at.duration_since(*start));
    o.joined_at = Some(joined_at);

    Ok((rd, wr, threshold))
}

async fn hold_loop(
    rd: &mut Reader,
    wr: &mut OwnedWriteHalf,
    o: &mut PlayerOutcome,
    ids: &Ids,
    hold: Duration,
    threshold: i32,
) -> Result<(), String> {
    let deadline = Instant::now() + hold;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(());
        }
        match tokio::time::timeout(remaining, read_packet(rd, threshold)).await {
            Ok(Ok((id, body, w))) => {
                o.bytes += w;
                if id == ids.cb_keep_alive {
                    wr.write_all(&frame(ids.sb_keep_alive, body.as_read_slice(), threshold))
                        .await
                        .map_err(|e| format!("ka-echo: {e}"))?;
                }
            }
            Ok(Err(e)) => return Err(format!("hold-read: {e}")),
            Err(_) => return Ok(()), // timeout reached -> hold window elapsed
        }
    }
}

async fn run_player(
    permit: tokio::sync::OwnedSemaphorePermit,
    name: String,
    cfg: Arc<Cfg>,
    ids: Arc<Ids>,
    stats: Arc<Stats>,
) -> PlayerOutcome {
    let start = Instant::now();
    let mut o = PlayerOutcome::default();

    let join = do_join(&start, &mut o, &cfg, &ids, &name).await;
    // Free the ramp slot as soon as the join resolves (success or failure), so
    // concurrency caps simultaneous *joins*, not the held population.
    drop(permit);

    let (mut rd, mut wr, threshold) = match join {
        Ok(halves) => halves,
        Err(e) => {
            o.error = Some(e);
            stats.errors.fetch_add(1, Ordering::Relaxed);
            return o;
        }
    };

    stats.joined_total.fetch_add(1, Ordering::Relaxed);
    stats.live.fetch_add(1, Ordering::Relaxed);

    if cfg.hold > Duration::ZERO
        && let Err(e) = hold_loop(&mut rd, &mut wr, &mut o, &ids, cfg.hold, threshold).await
    {
        o.error = Some(e);
        stats.errors.fetch_add(1, Ordering::Relaxed);
    }

    stats.live.fetch_sub(1, Ordering::Relaxed);
    o
}

// ---------------------------------------------------------------------------
// Argument parsing + main
// ---------------------------------------------------------------------------

fn next_val(args: &[String], i: &mut usize) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("missing value for {}", args[*i - 1]))
}

fn parse_args() -> Result<Cfg, String> {
    let mut addr = "[::1]:65535".to_string();
    let mut players = 1000usize;
    let mut concurrency = 256usize;
    let mut protocol = 767i32;
    let mut hold = 0u64;
    let mut name_prefix = "Bench".to_string();
    let mut known_core = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--addr" => addr = next_val(&args, &mut i)?,
            "--players" => {
                players = next_val(&args, &mut i)?
                    .parse()
                    .map_err(|_| "bad --players")?
            }
            "--concurrency" => {
                concurrency = next_val(&args, &mut i)?
                    .parse()
                    .map_err(|_| "bad --concurrency")?
            }
            "--protocol" => {
                protocol = next_val(&args, &mut i)?
                    .parse()
                    .map_err(|_| "bad --protocol")?
            }
            "--hold" => hold = next_val(&args, &mut i)?.parse().map_err(|_| "bad --hold")?,
            "--name-prefix" => name_prefix = next_val(&args, &mut i)?,
            "--known-core" => known_core = true,
            "--help" | "-h" => return Err("help".to_string()),
            other => return Err(format!("unknown flag: {other}")),
        }
        i += 1;
    }

    if players == 0 {
        return Err("--players must be > 0".to_string());
    }
    let concurrency = concurrency.clamp(1, players);
    let port = addr
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(25567u16);

    Ok(Cfg {
        addr,
        host: "localhost".to_string(),
        port,
        players,
        concurrency,
        protocol,
        hold: Duration::from_secs(hold),
        name_prefix,
        known_core,
    })
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[idx]
}

#[tokio::main]
async fn main() {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            if e != "help" {
                eprintln!("error: {e}\n");
            }
            eprintln!("{}", env!("CARGO_PKG_NAME"));
            eprintln!(
                "usage: cargo run --release --example bench -- \
                 [--addr H:P] [--players N] [--concurrency C] \
                 [--protocol P] [--hold SECS] [--name-prefix S] [--known-core]"
            );
            std::process::exit(if e == "help" { 0 } else { 2 });
        }
    };

    let ids = match resolve_ids(cfg.protocol) {
        Ok(i) => Arc::new(i),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };

    if cfg!(debug_assertions) {
        eprintln!("WARNING: built without --release; numbers will be misleading.\n");
    }

    println!("Hollow load benchmark");
    println!("  target       {}", cfg.addr);
    println!(
        "  protocol     {} ({:?}{})",
        cfg.protocol,
        ids.ver,
        if ids.modern {
            ", configuration phase"
        } else {
            ""
        }
    );
    println!("  players      {}", cfg.players);
    println!("  concurrency  {}", cfg.concurrency);
    println!(
        "  known packs  {}",
        if cfg.known_core {
            "advertised list"
        } else {
            "empty list"
        }
    );
    println!(
        "  hold         {}",
        if cfg.hold.is_zero() {
            "disconnect after join".to_string()
        } else {
            format!("{}s in Play (keep-alive echo)", cfg.hold.as_secs())
        }
    );
    println!();

    let cfg = Arc::new(cfg);
    let stats = Arc::new(Stats::default());
    let sem = Arc::new(Semaphore::new(cfg.concurrency));
    let bench_start = Instant::now();

    // Live progress line.
    let monitor = {
        let stats = stats.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(500));
            loop {
                interval.tick().await;
                let live = stats.live.load(Ordering::Relaxed);
                if live > stats.peak.load(Ordering::Relaxed) {
                    stats.peak.store(live, Ordering::Relaxed);
                }
                eprintln!(
                    "[{:>6.1}s] joined={} live={} peak={} errors={}",
                    bench_start.elapsed().as_secs_f64(),
                    stats.joined_total.load(Ordering::Relaxed),
                    live,
                    stats.peak.load(Ordering::Relaxed),
                    stats.errors.load(Ordering::Relaxed),
                );
            }
        })
    };

    // Ramp: spawn players, gated by the concurrency semaphore.
    let mut handles = Vec::with_capacity(cfg.players);
    for i in 0..cfg.players {
        let permit = sem.clone().acquire_owned().await.unwrap();
        let name = format!("{}-{i}", cfg.name_prefix);
        handles.push(tokio::spawn(run_player(
            permit,
            name,
            cfg.clone(),
            ids.clone(),
            stats.clone(),
        )));
    }

    let mut outcomes = Vec::with_capacity(handles.len());
    for h in handles {
        outcomes.push(h.await.unwrap_or_default());
    }
    monitor.abort();
    let wall = bench_start.elapsed();

    // ---- aggregate ----
    let n_joined = outcomes.iter().filter(|o| o.join_latency.is_some()).count();
    let n_failed = outcomes.len() - n_joined;
    let hold_failures = outcomes
        .iter()
        .filter(|o| o.joined_at.is_some() && o.error.is_some())
        .count();
    let ramp_secs = outcomes
        .iter()
        .filter_map(|o| o.joined_at)
        .max()
        .map_or(0.0, |last| last.duration_since(bench_start).as_secs_f64());
    let total_bytes: u64 = outcomes.iter().map(|o| o.bytes).sum();

    let collect_ms = |f: &dyn Fn(&PlayerOutcome) -> Option<Duration>| -> Vec<f64> {
        let mut v: Vec<f64> = outcomes
            .iter()
            .filter_map(f)
            .map(|d| d.as_secs_f64() * 1000.0)
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v
    };
    let connect_ms = collect_ms(&|o| o.connect_latency);
    let login_ms = collect_ms(&|o| o.login_latency);
    let join_ms = collect_ms(&|o| o.join_latency);

    let mut hist: HashMap<&str, usize> = HashMap::new();
    for o in &outcomes {
        if let Some(e) = &o.error {
            *hist
                .entry(e.split(':').next().unwrap_or("error"))
                .or_default() += 1;
        }
    }

    let secs = wall.as_secs_f64().max(1e-9);
    println!("\n==================== results ====================");
    println!("wall time          {:.2}s", secs);
    println!(
        "joined             {}/{}  ({:.1}%)",
        n_joined,
        outcomes.len(),
        100.0 * n_joined as f64 / outcomes.len() as f64
    );
    println!("failed             {n_failed}");
    println!("hold failures      {hold_failures}");
    if ramp_secs > 0.0 {
        println!("join ramp          {:.3}s", ramp_secs);
        println!(
            "join throughput    {:.0} joins/s",
            n_joined as f64 / ramp_secs
        );
    }
    println!("peak concurrent    {}", stats.peak.load(Ordering::Relaxed));
    println!(
        "bytes received     {:.1} MiB  ({:.1} MiB/s)",
        total_bytes as f64 / (1024.0 * 1024.0),
        total_bytes as f64 / (1024.0 * 1024.0) / secs
    );
    println!("\nlatency to tcp-connect (ms)");
    println!(
        "  p50 {:.1}   p90 {:.1}   p99 {:.1}   max {:.1}",
        pct(&connect_ms, 0.50),
        pct(&connect_ms, 0.90),
        pct(&connect_ms, 0.99),
        connect_ms.last().copied().unwrap_or(0.0)
    );
    println!("latency to login-success (ms)");
    println!(
        "  p50 {:.1}   p90 {:.1}   p99 {:.1}   max {:.1}",
        pct(&login_ms, 0.50),
        pct(&login_ms, 0.90),
        pct(&login_ms, 0.99),
        login_ms.last().copied().unwrap_or(0.0)
    );
    println!("latency to Play Join Game (ms)");
    println!(
        "  p50 {:.1}   p90 {:.1}   p99 {:.1}   max {:.1}",
        pct(&join_ms, 0.50),
        pct(&join_ms, 0.90),
        pct(&join_ms, 0.99),
        join_ms.last().copied().unwrap_or(0.0)
    );

    if !hist.is_empty() {
        println!("\nerrors by phase");
        let mut rows: Vec<(&str, usize)> = hist.into_iter().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.1));
        for (phase, count) in rows {
            println!("  {phase:<16} {count}");
        }
    }
    println!("=================================================");
}
