// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, hash_map::Entry};
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::connection::client_connection::{ClientConnection, ConnShared};
use crate::server::log;

const REDACTED_ADDRESS: &str = "<redacted>";

pub struct Connections {
    roster: Mutex<Roster>,
    log_players_ip: bool,
}

#[derive(Default)]
struct Roster {
    connections: HashMap<Uuid, Arc<ConnShared>>,
    snapshot: Option<Arc<[Arc<ConnShared>]>>,
}

impl Connections {
    pub fn new(log_players_ip: bool) -> Connections {
        Connections {
            roster: Mutex::new(Roster::default()),
            log_players_ip,
        }
    }

    pub fn count(&self) -> usize {
        self.roster.lock().unwrap().connections.len()
    }

    pub fn all_shared(&self) -> Vec<Arc<ConnShared>> {
        self.roster
            .lock()
            .unwrap()
            .connections
            .values()
            .cloned()
            .collect()
    }

    pub(crate) fn all_shared_arc(&self) -> Arc<[Arc<ConnShared>]> {
        let mut roster = self.roster.lock().unwrap();
        if let Some(snapshot) = &roster.snapshot {
            return snapshot.clone();
        }
        let snapshot: Arc<[_]> = roster.connections.values().cloned().collect();
        roster.snapshot = Some(snapshot.clone());
        snapshot
    }

    pub fn add_connection(
        &self,
        connection: &ClientConnection,
    ) -> Result<(), Box<hollow_text::Component>> {
        let msgs = &connection.server.config.messages;
        let shared = &connection.shared;
        let uuid = shared
            .uuid()
            .ok_or_else(|| Box::new(msgs.missing_profile.clone()))?;
        {
            let mut roster = self.roster.lock().unwrap();
            let limit = connection.server.config.max_players;
            if limit > 0 && roster.connections.len() >= limit as usize {
                return Err(Box::new(msgs.server_full.clone()));
            }
            match roster.connections.entry(uuid) {
                Entry::Vacant(entry) => entry.insert(shared.clone()),
                Entry::Occupied(_) => {
                    return Err(Box::new(msgs.already_connected.clone()));
                }
            };
            roster.snapshot = None;
        }

        if log::level() >= 2 {
            let address = if self.log_players_ip {
                shared.address()
            } else {
                REDACTED_ADDRESS.to_string()
            };
            log::info(format!(
                "Player {} connected ({}) [{:?}]",
                shared.username().unwrap_or_default(),
                address,
                connection.version()
            ));
        }
        Ok(())
    }

    pub fn remove_connection(&self, connection: &ClientConnection) -> bool {
        let Some(uuid) = connection.shared.uuid() else {
            return false;
        };
        {
            let mut roster = self.roster.lock().unwrap();
            match roster.connections.entry(uuid) {
                Entry::Occupied(entry) if Arc::ptr_eq(entry.get(), &connection.shared) => {
                    entry.remove();
                    roster.snapshot = None;
                }
                _ => return false,
            }
        }
        if log::level() >= 2 {
            log::info(format!(
                "Player {} disconnected",
                connection.shared.username().unwrap_or_default()
            ));
        }
        true
    }
}
