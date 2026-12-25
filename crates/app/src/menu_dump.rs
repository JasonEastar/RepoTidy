//! `repotidy --dump-menu`: scans once, builds the real NSMenu and prints its
//! structure plus timings. Diagnostic for terminals and scripted checks.

use std::time::Instant;

use objc2::MainThreadMarker;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSMenu;
use repotidy_core::scan;

use crate::menu_builder::{Builder, Symbols};

pub fn run(mtm: MainThreadMarker, target: &AnyObject) {
    let started = Instant::now();
    let servers = scan();
    let scan_time = started.elapsed();

    let menu = NSMenu::new(mtm);
    let started = Instant::now();
    Builder { mtm, target, symbols: Symbols::new() }.rebuild(&menu, &servers);
    let build_time = started.elapsed();

    print_menu(&menu, 0);
    println!("-- {} ports · scan {scan_time:.1?} · build {build_time:.1?}", servers.len());
}

fn print_menu(menu: &NSMenu, depth: usize) {
    let indent = "    ".repeat(depth);
    for item in menu.itemArray().iter() {
        if item.isSeparatorItem() {
            println!("{indent}--------");
            continue;
        }
        let mut flags = Vec::new();
        if item.isSectionHeader() {
            flags.push("header".to_owned());
        } else if !item.isEnabled() {
            flags.push("disabled".to_owned());
        }
        if item.image().is_some() {
            flags.push("icon".to_owned());
        }
        if item.isAlternate() {
            flags.push("alt".to_owned());
        }
        let key = item.keyEquivalent().to_string();
        if !key.is_empty() {
            flags.push(format!("key={key}"));
        }
        if let Some(action) = item.action() {
            flags.push(format!("action={}", action.name().to_string_lossy()));
        }
        println!("{indent}{}  [{}]", item.title(), flags.join(" "));
        if let Some(subtitle) = item.subtitle() {
            println!("{indent}  {subtitle}");
        }
        if let Some(submenu) = item.submenu() {
            print_menu(&submenu, depth + 1);
        }
    }
}
