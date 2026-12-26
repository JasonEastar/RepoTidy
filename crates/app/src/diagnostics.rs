//! Command-line diagnostics: they show what the UI shows without a click.
//!
//! - `--dump-menu` prints the real main menu and how long building it took.
//! - `--dump-cleanup [folder…]` runs the disk scan (read-only; every project
//!   folder of the machine by default) and lists what it found.
//! - `--snapshot-cleanup <prefix> [folder…]` renders the cleanup window to
//!   `<prefix>-<tab>.png` after such a scan.

use std::path::PathBuf;
use std::time::Instant;

use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSBitmapImageFileType, NSMenu};
use objc2_foundation::{NSDictionary, NSString};
use repotidy_core::format;

use crate::cleanup_state::Category;
use crate::cleanup_window::CleanupWindow;
use crate::menu_controller::MenuController;
use crate::{menu_text, strings};

pub fn menu(mtm: MainThreadMarker, controller: &MenuController) {
    let menu = NSMenu::new(mtm);
    let started = Instant::now();
    controller.refresh_main(&menu);
    let elapsed = started.elapsed();
    print_menu(&menu, 0);
    println!("-- {} ports · scan + build {elapsed:.1?}", controller.ivars().servers.borrow().len());
}

/// Scans `folders`, or every default root when none are given.
fn scan(window: &CleanupWindow, folders: Vec<PathBuf>) {
    let started = Instant::now();
    window.start_scan((!folders.is_empty()).then_some(folders));
    window.finish_scan();
    println!("-- disk scan {:.1?}", started.elapsed());
}

pub fn cleanup(window: &CleanupWindow, folders: Vec<PathBuf>) {
    scan(window, folders);
    window.with_state(|state| {
        for (index, category) in Category::ALL.into_iter().enumerate() {
            let count = state.in_category(category).count();
            println!("{} ({count})", strings::tab(index, state.in_category(category).map(|item| item.bytes).sum()));
            for item in state.in_category(category) {
                println!("  {:>8}  {}  [{}]", format::bytes(item.bytes), menu_text::clean_name(item), menu_text::clean_subtitle(item));
            }
        }
        for folder in state.denied() {
            println!("denied: {}", folder.display());
        }
    });
}

pub fn snapshot(window: &CleanupWindow, prefix: &str, folders: Vec<PathBuf>) {
    scan(window, folders);
    for (index, category) in Category::ALL.into_iter().enumerate() {
        window.select_tab(category);
        window.pick_stale();
        let view = window.widgets().window.contentView().expect("window has content");
        view.layoutSubtreeIfNeeded();
        view.displayIfNeeded();
        let bounds = view.bounds();
        let Some(image) = view.bitmapImageRepForCachingDisplayInRect(bounds) else { continue };
        view.cacheDisplayInRect_toBitmapImageRep(bounds, &image);
        // SAFETY: an empty property dictionary is valid for PNG.
        let png = unsafe { image.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
        let path = format!("{prefix}-{index}.png");
        let written = png.is_some_and(|png| png.writeToFile_atomically(&NSString::from_str(&path), true));
        println!("{path}: {}", if written { "ok" } else { "failed" });
    }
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
        if item.state() != 0 {
            flags.push("checked".to_owned());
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
