// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::registry::Version;

use crate::connection::ClientConnection;
use crate::packets::play::close_screen::PacketCloseScreen;
use crate::packets::play::open_screen::PacketOpenScreen;
use crate::packets::play::set_slot::PacketSetSlot;
use crate::packets::play::window_items::PacketWindowItems;
use crate::placeholders::Placeholders;
use crate::play::actions;

pub const WINDOW_ID: i32 = 1;

pub fn open(conn: &ClientConnection, menu_id: &str, ph: &Placeholders) {
    let Some(menu) = conn.server.config.menus.get(menu_id) else {
        return;
    };
    *conn.shared.open_menu.lock().unwrap() = Some(menu.id.clone());
    let title = hollow_text::parse(&ph.apply(&menu.title));
    conn.send_packet(&PacketOpenScreen {
        window_id: WINDOW_ID,
        rows: menu.rows(),
        title,
    });
    conn.send_packet(&PacketWindowItems {
        window_id: WINDOW_ID,
        menu,
        placeholders: ph,
    });
}

pub fn close(conn: &ClientConnection) {
    let had = conn.shared.open_menu.lock().unwrap().take();
    if had.is_some() {
        conn.send_packet(&PacketCloseScreen {
            window_id: WINDOW_ID,
        });
    }
}

pub fn handle_click(conn: &ClientConnection, window_id: i32, slot: i16) -> i32 {
    if window_id != WINDOW_ID {
        return 0;
    }
    let menu = {
        let open = conn.shared.open_menu.lock().unwrap();
        open.as_ref()
            .and_then(|id| conn.server.config.menus.get(id))
    };
    let Some(menu) = menu else {
        return 0;
    };
    let ph = conn.placeholders();
    // Resend contents so the client does not keep a ghost item on the cursor.
    conn.send_packet(&PacketWindowItems {
        window_id: WINDOW_ID,
        menu,
        placeholders: &ph,
    });
    if conn.version().less(Version::V1_17_1) {
        conn.send_packet(&PacketSetSlot {
            window_id: -1,
            slot: -1,
            material: None,
            amount: 0,
            name: "",
            lore: &[],
            placeholders: &ph,
        });
    }
    if let Some(item) = menu.items.get(&slot) {
        actions::execute(conn, &item.on_click, &ph);
    }
    menu.rows() * 9
}

pub fn handle_close(conn: &ClientConnection, window_id: i32) {
    if window_id == WINDOW_ID {
        conn.shared.open_menu.lock().unwrap().take();
    }
}
