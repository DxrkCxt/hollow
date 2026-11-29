// SPDX-License-Identifier: GPL-3.0-only

//! Reads stdin lines on a thread
//! and dispatches console commands.

use std::io::BufRead;
use std::sync::Arc;

use crate::server::HollowServer;
use crate::server::commands;

pub fn start(server: Arc<HollowServer>) {
    let exit_on_eof = std::env::var("HOLLOW_EXIT_ON_STDIN_EOF")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let server = Arc::downgrade(&server);
    let _ = std::thread::Builder::new()
        .name("hollow-commands".to_string())
        .spawn(move || {
            let stdin = std::io::stdin();
            let mut lines = stdin.lock().lines();
            while let Some(Ok(line)) = lines.next() {
                let cmd = line.trim();
                if !cmd.is_empty() {
                    let Some(server) = server.upgrade() else {
                        break;
                    };
                    commands::dispatch(&server, cmd);
                }
            }
            if exit_on_eof && let Some(server) = server.upgrade() {
                server.request_shutdown();
            }
        });
}
