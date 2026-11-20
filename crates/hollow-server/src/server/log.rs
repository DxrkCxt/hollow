// SPDX-License-Identifier: GPL-3.0-only

//! Leveled console logging with optional file output.
//!
//! Levels: 0 = errors, 1 = +warnings, 2 = +info, 3 = +debug.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, PoisonError};

use time::OffsetDateTime;
use time::macros::format_description;

static LEVEL: AtomicI32 = AtomicI32::new(2);
static FILE_ENABLED: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<File>> = Mutex::new(None);

pub fn set_level(level: i32) {
    LEVEL.store(level, Ordering::Relaxed);
}

pub(crate) fn set_file(path: Option<&Path>) {
    let file = path.and_then(|path| {
        let result = OpenOptions::new().create(true).append(true).open(path);
        match result {
            Ok(file) => Some(file),
            Err(error) => {
                let _ = writeln!(
                    io::stderr().lock(),
                    "WARN: cannot open log file {}: {error}",
                    path.display(),
                );
                None
            }
        }
    });
    let mut sink = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    *sink = file;
    FILE_ENABLED.store(sink.is_some(), Ordering::Relaxed);
}

pub fn level() -> i32 {
    LEVEL.load(Ordering::Relaxed)
}

pub fn is_debug() -> bool {
    level() >= 3
}

fn timestamp() -> String {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let fmt = format_description!("[hour]:[minute]:[second]");
    now.format(&fmt).unwrap_or_default()
}

fn emit(tag: &str, message: &str, to_stderr: bool) {
    let line = format!("{} {}: {}\n", timestamp(), tag, message);
    if to_stderr {
        eprint!("{line}");
    } else {
        print!("{line}");
    }
    if FILE_ENABLED.load(Ordering::Relaxed) {
        let mut sink = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = sink.as_mut()
            && let Err(error) = file.write_all(line.as_bytes())
        {
            *sink = None;
            FILE_ENABLED.store(false, Ordering::Relaxed);
            drop(sink);
            let _ = writeln!(
                io::stderr().lock(),
                "WARN: file logging disabled after a write error: {error}",
            );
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
