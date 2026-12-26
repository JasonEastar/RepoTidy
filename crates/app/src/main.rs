//! RepoTidy menu bar app: native NSStatusItem + NSMenu, NSMenuItem, no webview.

mod actions;
mod cleanup_row;
mod cleanup_state;
mod cleanup_trash;
mod cleanup_view;
mod cleanup_window;
mod diagnostics;
mod dialogs;
mod menu_builder;
mod menu_controller;
mod menu_kit;
mod menu_text;
mod qr;
mod stop_flow;
mod strings;
mod system;

use objc2::{DefinedClass, sel};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSVariableStatusItemLength,
};
use objc2_foundation::{MainThreadMarker, NSString};

use menu_controller::MenuController;

/// SF Symbol shown in the menu bar (template: follows light/dark automatically).
const STATUS_SYMBOL: &str = "server.rack";

fn main() {
    let mtm = MainThreadMarker::new().expect("must start on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon, no app menu; also set via LSUIElement in the bundle.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let controller = MenuController::new(mtm);
    let mut args = std::env::args().skip(1);
    let mut open_cleanup = false;
    match args.next().as_deref() {
        Some("--dump-menu") => return diagnostics::menu(mtm, &controller),
        Some("--dump-cleanup") => return diagnostics::cleanup(&controller.ivars().cleanup, args.map(Into::into).collect()),
        Some("--snapshot-cleanup") => {
            let prefix = args.next().unwrap_or_else(|| "cleanup".to_owned());
            return diagnostics::snapshot(&controller.ivars().cleanup, &prefix, args.map(Into::into).collect());
        }
        Some("--open-cleanup") => open_cleanup = true,
        _ => {}
    }
    install_window_shortcuts(mtm);
    let menu = NSMenu::new(mtm);
    // Rows are enabled/disabled explicitly by the builder.
    menu.setAutoenablesItems(false);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));

    let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = status_item.button(mtm) {
        let name = NSString::from_str(strings::APP_NAME);
        match NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(STATUS_SYMBOL), Some(&name)) {
            Some(icon) => button.setImage(Some(&icon)),
            None => button.setTitle(&name),
        }
        button.setToolTip(Some(&name));
    }
    status_item.setMenu(Some(&menu));

    if open_cleanup {
        controller.ivars().cleanup.show();
    }

    // `controller`, `menu` and `status_item` live on this frame until exit:
    // `run` only returns when the app terminates.
    app.run();
}

/// ⌘W for the cleanup window. A menu bar app shows no main menu, but AppKit
/// still looks up key equivalents in it.
fn install_window_shortcuts(mtm: MainThreadMarker) {
    let close = NSMenuItem::new(mtm);
    close.setTitle(&NSString::from_str(strings::CLOSE_WINDOW));
    close.setKeyEquivalent(&NSString::from_str("w"));
    // SAFETY: performClose: is a standard NSWindow action; a nil target sends
    // it to the key window.
    unsafe { close.setAction(Some(sel!(performClose:))) };
    let window_menu = NSMenu::new(mtm);
    window_menu.addItem(&close);
    let holder = NSMenuItem::new(mtm);
    holder.setSubmenu(Some(&window_menu));
    let main_menu = NSMenu::new(mtm);
    main_menu.addItem(&holder);
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&main_menu));
}
