//! What happens when a menu item is chosen.
//!
//! Every handler first clones the row's data out of the controller and drops
//! the borrow: modal dialogs spin the run loop, and the cleanup timer may
//! touch the same state while one is open.

use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::NSMenuItem;
use repotidy_core::{HeavyProcess, Server, format, netif};

use crate::menu_controller::MenuController;
use crate::stop_flow::{self, Target};
use crate::{dialogs, menu_builder, menu_text, qr, strings, system};

fn index(sender: &NSMenuItem) -> Option<usize> {
    usize::try_from(sender.tag()).ok()
}

fn server(controller: &MenuController, sender: &NSMenuItem) -> Option<Server> {
    controller.ivars().servers.borrow().get(index(sender)?).cloned()
}

fn heavy(controller: &MenuController, sender: &NSMenuItem) -> Option<HeavyProcess> {
    controller.ivars().heavy.borrow().get(index(sender)?).cloned()
}

/// "http://192.168.1.20:3000", when this Mac has a LAN address.
fn lan_url(server: &Server) -> Option<String> {
    netif::lan_ipv4().map(|address| format!("http://{address}:{}", server.port))
}

pub fn open_server(controller: &MenuController, sender: &NSMenuItem) {
    if let Some(server) = server(controller, sender) {
        system::open_url(&server.url());
    }
}

pub fn copy_url(controller: &MenuController, sender: &NSMenuItem, lan: bool) {
    let Some(server) = server(controller, sender) else { return };
    let url = if lan { lan_url(&server) } else { Some(server.url()) };
    if let Some(url) = url {
        system::copy_text(&url);
    }
}

pub fn show_qr(controller: &MenuController, sender: &NSMenuItem) {
    if let Some(url) = server(controller, sender).as_ref().and_then(lan_url) {
        qr::show(controller.mtm(), &url);
    }
}

pub fn reveal_server_folder(controller: &MenuController, sender: &NSMenuItem) {
    let Some(server) = server(controller, sender) else { return };
    if let Some(folder) = server.project.map(|project| project.root).or(server.cwd) {
        system::reveal_in_finder(&folder);
    }
}

pub fn stop_server(controller: &MenuController, sender: &NSMenuItem, force: bool) {
    let Some(server) = server(controller, sender) else { return };
    if let Some(container) = &server.container {
        return stop_flow::confirm_and_stop_container(controller.mtm(), container);
    }
    let mut detail = menu_text::process_line(&server.process_name, server.pid);
    if let Some(cwd) = &server.cwd {
        detail.push_str(&format!("\n{}", menu_text::short_path(cwd)));
    }
    let what = format!("{} trên cổng {}", server.display_name(), server.port);
    stop_flow::confirm_and_stop(controller.mtm(), &Target { process: server.process(), what, detail }, force);
}

/// Stops every dev server of the chosen row's project with one confirmation.
pub fn stop_project(controller: &MenuController, sender: &NSMenuItem) {
    let Some(server) = server(controller, sender) else { return };
    let servers = controller.ivars().servers.borrow().clone();
    let siblings: Vec<&Server> = menu_builder::project_servers(&servers, &server).collect();
    let detail: Vec<String> = siblings
        .iter()
        .map(|sibling| format!("Cổng {} · {} · PID {}", sibling.port, sibling.process_name, sibling.pid))
        .collect();
    // One process may own several ports: signal it once.
    let mut processes: Vec<_> = siblings.iter().map(|sibling| sibling.process()).collect();
    processes.sort_by_key(|process| process.pid);
    processes.dedup();
    let title = strings::stop_project_title(server.display_name(), siblings.len());
    stop_flow::confirm_and_stop_all(controller.mtm(), &title, &detail.join("\n"), &processes);
}

pub fn stop_heavy(controller: &MenuController, sender: &NSMenuItem, force: bool) {
    let Some(process) = heavy(controller, sender) else { return };
    let mut detail = format!(
        "{} · {}",
        menu_text::process_line(&process.name, process.process.pid),
        format::bytes(process.memory_bytes)
    );
    if let Some(exe) = &process.exe {
        detail.push_str(&format!("\n{}", menu_text::short_path(exe)));
    }
    let target = Target { process: process.process, what: process.name.clone(), detail };
    stop_flow::confirm_and_stop(controller.mtm(), &target, force);
}

pub fn toggle_login(controller: &MenuController) {
    if let Err(error) = system::set_launch_at_login(!system::launches_at_login()) {
        dialogs::inform(controller.mtm(), strings::LOGIN_FAILED_TITLE, &error);
    }
}
