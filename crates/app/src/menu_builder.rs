//! Builds the main menu from a port scan and the memory list.
//!
//! Each row carries its index into the controller's data as `tag`; the
//! controller maps it back when an action fires.

use std::net::Ipv4Addr;

use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSImage, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use repotidy_core::{HeavyProcess, Server, format};

use crate::menu_kit::Kit;
use crate::{menu_text, strings};

/// Rows beyond this many get no number shortcut.
const MAX_SHORTCUTS: usize = 9;

/// Everything the main menu shows, gathered right before it opens.
pub struct Snapshot<'a> {
    pub servers: &'a [Server],
    pub heavy: &'a [HeavyProcess],
    /// This Mac's address on the local network, for exposed servers.
    pub lan: Option<Ipv4Addr>,
    /// Total of the last disk scan, 0 if there was none.
    pub cleanup_bytes: u64,
    pub launches_at_login: bool,
}

/// Replaces the whole menu content.
pub fn rebuild(kit: &Kit, menu: &NSMenu, snapshot: &Snapshot) {
    menu.removeAllItems();
    let servers = snapshot.servers;
    let (dev, others): (Vec<_>, Vec<_>) = servers.iter().enumerate().partition(|(_, s)| s.is_dev_server());

    if dev.is_empty() {
        menu.addItem(&kit.label(strings::EMPTY));
    } else {
        menu.addItem(&kit.header(strings::SECTION_DEV));
        for (position, (index, server)) in dev.iter().enumerate() {
            let shortcut = (position < MAX_SHORTCUTS).then(|| (position + 1).to_string());
            let submenu = server_submenu(kit, *index, server, snapshot, shortcut.as_deref());
            let port = server.port.to_string();
            menu.addItem(&kit.row(&port, server.display_name(), &menu_text::subtitle(server), status_icon(kit, server), &submenu));
        }
    }

    menu.addItem(&kit.separator());
    if !others.is_empty() {
        let submenu = NSMenu::new(kit.mtm);
        for (index, server) in &others {
            // The long tail stays one line per port; details go in a tooltip.
            let row = kit.row(&server.port.to_string(), server.display_name(), "", status_icon(kit, server), &server_submenu(kit, *index, server, snapshot, None));
            row.setToolTip(Some(&NSString::from_str(&menu_text::subtitle(server))));
            submenu.addItem(&row);
        }
        menu.addItem(&kit.parent(&strings::others(others.len()), &submenu));
    }
    if !snapshot.heavy.is_empty() {
        menu.addItem(&heavy_item(kit, snapshot.heavy));
    }
    let cleanup_title = match snapshot.cleanup_bytes {
        0 => strings::CLEANUP.to_owned(),
        bytes => format!("{} · {}", strings::CLEANUP, format::bytes(bytes)),
    };
    menu.addItem(&kit.action(&cleanup_title, sel!(openCleanup:), 0));

    menu.addItem(&kit.separator());
    let login = kit.action(strings::LAUNCH_AT_LOGIN, sel!(toggleLogin:), 0);
    login.setState(if snapshot.launches_at_login { NSControlStateValueOn } else { NSControlStateValueOff });
    menu.addItem(&login);
    let quit = kit.item(strings::QUIT, Some(sel!(terminate:)), "q");
    // SAFETY: nil target routes terminate: up the responder chain to NSApp.
    unsafe { quit.setTarget(None) };
    menu.addItem(&quit);
}

/// Dot colour tells the most important thing about a server at a glance.
fn status_icon<'a>(kit: &'a Kit, server: &Server) -> Option<&'a NSImage> {
    let symbols = kit.symbols;
    let icon = if server.container.is_some() {
        &symbols.container
    } else if server.blocked.is_some() {
        &symbols.locked
    } else if server.exposed {
        &symbols.exposed
    } else if menu_text::uptime_secs(server) >= menu_text::STALE_SERVER_SECS {
        &symbols.stale
    } else {
        &symbols.local
    };
    icon.as_deref()
}

/// Every action for one server. `shortcut` sits on "open in browser" here
/// rather than on the parent row: AppKit does not dispatch actions or key
/// equivalents of an item that owns a submenu.
fn server_submenu(kit: &Kit, index: usize, server: &Server, snapshot: &Snapshot, shortcut: Option<&str>) -> Retained<NSMenu> {
    let menu = NSMenu::new(kit.mtm);
    let open = kit.action(strings::OPEN_BROWSER, sel!(openServer:), index);
    if let Some(key) = shortcut {
        open.setKeyEquivalent(&NSString::from_str(key));
        open.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
    }
    menu.addItem(&open);
    menu.addItem(&kit.action(strings::COPY_URL, sel!(copyUrl:), index));
    if server.exposed && snapshot.lan.is_some() {
        menu.addItem(&kit.action(strings::COPY_LAN_URL, sel!(copyLanUrl:), index));
        menu.addItem(&kit.action(strings::SHOW_QR, sel!(showQr:), index));
    }
    if server.container.is_none() && server.cwd.as_ref().is_some_and(|cwd| cwd.parent().is_some()) {
        menu.addItem(&kit.action(strings::REVEAL_FOLDER, sel!(revealFolder:), index));
    }
    menu.addItem(&kit.separator());

    if server.container.is_some() {
        menu.addItem(&kit.action(strings::STOP_CONTAINER, sel!(stopServer:), index));
        return menu;
    }
    match server.blocked {
        Some(reason) => menu.addItem(&kit.label(strings::blocked(reason))),
        None => {
            menu.addItem(&kit.action(strings::STOP, sel!(stopServer:), index));
            // Holding Option swaps the item above for the forceful variant.
            let force = kit.action(strings::FORCE_STOP, sel!(forceStopServer:), index);
            force.setAlternate(true);
            force.setKeyEquivalentModifierMask(NSEventModifierFlags::Option);
            menu.addItem(&force);
            let siblings = project_servers(snapshot.servers, server).count();
            if siblings > 1 {
                let title = strings::stop_project(server.display_name(), siblings);
                menu.addItem(&kit.action(&title, sel!(stopProject:), index));
            }
        }
    }
    menu.addItem(&kit.label(&menu_text::process_line(&server.process_name, server.pid)));
    menu
}

/// Killable dev servers (not containers) of the same project as `server`.
pub fn project_servers<'a>(servers: &'a [Server], server: &'a Server) -> impl Iterator<Item = &'a Server> {
    let root = server.project.as_ref().map(|project| &project.root);
    servers.iter().filter(move |other| {
        root.is_some()
            && other.container.is_none()
            && other.is_dev_server()
            && other.project.as_ref().map(|project| &project.root) == root
    })
}

fn heavy_item(kit: &Kit, heavy: &[HeavyProcess]) -> Retained<NSMenuItem> {
    let submenu = NSMenu::new(kit.mtm);
    for (index, process) in heavy.iter().enumerate() {
        let actions = NSMenu::new(kit.mtm);
        actions.addItem(&kit.action(strings::KILL_PROCESS, sel!(stopHeavy:), index));
        let force = kit.action(strings::FORCE_STOP, sel!(forceStopHeavy:), index);
        force.setAlternate(true);
        force.setKeyEquivalentModifierMask(NSEventModifierFlags::Option);
        actions.addItem(&force);
        actions.addItem(&kit.label(&menu_text::process_line(&process.name, process.process.pid)));
        let size = format::bytes(process.memory_bytes);
        submenu.addItem(&kit.row(&size, &process.name, &menu_text::heavy_subtitle(process), kit.symbols.memory.as_deref(), &actions));
    }
    let total = format::bytes(heavy.iter().map(|process| process.memory_bytes).sum());
    kit.parent(&strings::heavy(heavy.len(), &total), &submenu)
}
