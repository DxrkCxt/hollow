// SPDX-License-Identifier: GPL-3.0-only

//! Leveled console logging with optional non-blocking daily-rotating file output.
//!
//! Levels: 0 = errors, 1 = +warnings, 2 = +info, 3 = +debug.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use time::macros::format_description;
use time::{Date, OffsetDateTime};

const LOG_QUEUE_CAPACITY: usize = 4096;

static LEVEL: AtomicI32 = AtomicI32::new(2);
static FILE_ENABLED: AtomicBool = AtomicBool::new(false);
static DROPPED_LINES: AtomicU64 = AtomicU64::new(0);
static FILE_WORKER: Mutex<Option<FileWorker>> = Mutex::new(None);

enum LogCommand {
    Write {
        date: Date,
        line: String,
    },
    #[cfg(test)]
    Flush(SyncSender<()>),
    Shutdown,
}

struct FileWorker {
    tx: SyncSender<LogCommand>,
    handle: Option<JoinHandle<()>>,
}

impl FileWorker {
    fn shutdown(mut self) {
        let _ = self.tx.send(LogCommand::Shutdown);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn set_level(level: i32) {
    LEVEL.store(level, Ordering::Relaxed);
}

fn current_local_datetime() -> OffsetDateTime {
    OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc())
}

/// Build the daily rotated path for `base` on `date`:
/// `logs/hollow.log` -> `logs/hollow-2026-11-29.log`,
/// `logs/hollow` -> `logs/hollow-2026-11-29`.
pub(crate) fn rotated_path(base: &Path, date: Date) -> PathBuf {
    let fmt = format_description!("[year]-[month]-[day]");
    let stamp = date.format(&fmt).unwrap_or_else(|_| "unknown".to_string());
    let parent = base.parent().unwrap_or_else(|| Path::new(""));
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("hollow");
    let filename = match base.extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() => format!("{stem}-{stamp}.{ext}"),
        _ => format!("{stem}-{stamp}"),
    };
    if parent.as_os_str().is_empty() {
        PathBuf::from(filename)
    } else {
        parent.join(filename)
    }
}

fn open_rotated_file(base: &Path, date: Date) -> io::Result<BufWriter<File>> {
    let target = rotated_path(base, date);
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new().create(true).append(true).open(&target)?;
    Ok(BufWriter::new(file))
}

fn spawn_file_worker(base: PathBuf) -> Option<FileWorker> {
    let today = current_local_datetime().date();
    let initial_writer = match open_rotated_file(&base, today) {
        Ok(writer) => writer,
        Err(error) => {
            let _ = writeln!(
                io::stderr().lock(),
                "WARN: cannot open log file {}: {error}",
                rotated_path(&base, today).display(),
            );
            return None;
        }
    };

    let (tx, rx) = mpsc::sync_channel::<LogCommand>(LOG_QUEUE_CAPACITY);
    let handle = thread::Builder::new()
        .name("hollow-logger".into())
        .spawn(move || {
            let mut active_date = today;
            let mut writer = Some(initial_writer);

            while let Ok(first) = rx.recv() {
                let mut stop = false;
                let mut pending = Some(first);
                while let Some(cmd) = pending.take() {
                    match cmd {
                        LogCommand::Write { date, line } => {
                            if let Some(ref mut w) = writer {
                                if date != active_date {
                                    let _ = w.flush();
                                    match open_rotated_file(&base, date) {
                                        Ok(next) => {
                                            *w = next;
                                            active_date = date;
                                        }
                                        Err(error) => {
                                            writer = None;
                                            FILE_ENABLED.store(false, Ordering::Relaxed);
                                            let _ = writeln!(
                                                io::stderr().lock(),
                                                "WARN: log rotation failed, disabling file logging: {error}",
                                            );
                                            continue;
                                        }
                                    }
                                }
                                if let Err(error) = w.write_all(line.as_bytes()) {
                                    writer = None;
                                    FILE_ENABLED.store(false, Ordering::Relaxed);
                                    let _ = writeln!(
                                        io::stderr().lock(),
                                        "WARN: file logging disabled after a write error: {error}",
                                    );
                                }
                            }
                        }
                        #[cfg(test)]
                        LogCommand::Flush(ack) => {
                            if let Some(ref mut w) = writer {
                                let _ = w.flush();
                            }
                            let _ = ack.send(());
                        }
                        LogCommand::Shutdown => {
                            stop = true;
                            break;
                        }
                    }
                    if let Ok(next) = rx.try_recv() {
                        pending = Some(next);
                    }
                }
                if let Some(ref mut w) = writer {
                    let _ = w.flush();
                }
                if stop {
                    break;
                }
            }
            if let Some(ref mut w) = writer {
                let _ = w.flush();
            }
        });

    match handle {
        Ok(handle) => Some(FileWorker {
            tx,
            handle: Some(handle),
        }),
        Err(error) => {
            let _ = writeln!(
                io::stderr().lock(),
                "WARN: cannot start log writer thread: {error}",
            );
            None
        }
    }
}

pub(crate) fn set_file(path: Option<&Path>) {
    let previous = {
        let mut guard = FILE_WORKER.lock().unwrap_or_else(PoisonError::into_inner);
        FILE_ENABLED.store(false, Ordering::Relaxed);
        guard.take()
    };
    if let Some(worker) = previous {
        worker.shutdown();
    }

    if let Some(path) = path
        && let Some(worker) = spawn_file_worker(path.to_path_buf())
    {
        let mut guard = FILE_WORKER.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(worker);
        FILE_ENABLED.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn shutdown_file() {
    set_file(None);
}

#[cfg(test)]
pub(crate) fn flush_file() {
    let tx = {
        let guard = FILE_WORKER.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_ref().map(|w| w.tx.clone())
    };
    if let Some(tx) = tx {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        if tx.send(LogCommand::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv();
        }
    }
}

pub fn level() -> i32 {
    LEVEL.load(Ordering::Relaxed)
}

pub fn is_debug() -> bool {
    level() >= 3
}

fn timestamp(now: OffsetDateTime) -> String {
    let fmt = format_description!("[hour]:[minute]:[second]");
    now.format(&fmt).unwrap_or_default()
}

fn emit(tag: &str, message: &str, to_stderr: bool) {
    let now = current_local_datetime();
    let line = format!("{} {}: {}\n", timestamp(now), tag, message);
    if to_stderr {
        eprint!("{line}");
    } else {
        print!("{line}");
    }
    if FILE_ENABLED.load(Ordering::Relaxed) {
        let guard = FILE_WORKER.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(worker) = guard.as_ref() {
            match worker.tx.try_send(LogCommand::Write {
                date: now.date(),
                line,
            }) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    DROPPED_LINES.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {
                    FILE_ENABLED.store(false, Ordering::Relaxed);
                }
            }
        }
    }
}

pub fn error(message: impl AsRef<str>) {
    if level() >= 0 {
        emit("ERROR", message.as_ref(), true);
    }
}

pub fn warning(message: impl AsRef<str>) {
    if level() >= 1 {
        emit("WARN", message.as_ref(), false);
    }
}

pub fn info(message: impl AsRef<str>) {
    if level() >= 2 {
        emit("INFO", message.as_ref(), false);
    }
}

pub fn debug(message: impl AsRef<str>) {
    if level() >= 3 {
        emit("DEBUG", message.as_ref(), false);
    }
}

pub(crate) fn trace_join(message: impl FnOnce() -> String) {
    if is_debug() {
        emit("JOIN", &message(), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    fn rotated_path_inserts_date_before_extension() {
        let date = Date::from_calendar_date(2026, Month::November, 29).unwrap();
        assert_eq!(
            rotated_path(Path::new("logs/hollow.log"), date),
            PathBuf::from("logs/hollow-2026-11-29.log")
        );
        assert_eq!(
            rotated_path(Path::new("hollow.log"), date),
            PathBuf::from("hollow-2026-11-29.log")
        );
        assert_eq!(
            rotated_path(Path::new("logs/hollow"), date),
            PathBuf::from("logs/hollow-2026-11-29")
        );
    }

    #[test]
    fn async_file_logger_writes_and_flushes_to_dated_file() {
        let unique = std::env::temp_dir().join(format!(
            "hollow-log-test-{}-{}",
            std::process::id(),
            current_local_datetime().unix_timestamp_nanos()
        ));
        let base = unique.join("server.log");
        let today = current_local_datetime().date();
        let expected_file = rotated_path(&base, today);

        set_file(Some(&base));
        info("async logger smoke line");
        flush_file();
        shutdown_file();

        let contents = fs::read_to_string(&expected_file).expect("log file should exist");
        assert!(contents.contains("INFO: async logger smoke line"));
        let _ = fs::remove_dir_all(&unique);
    }
}
