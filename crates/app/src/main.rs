//! RepoTidy menu bar app: native NSStatusItem + NSMenu, no webview.

mod dialogs;
mod menu_builder;
mod menu_controller;
mod menu_dump;
mod menu_text;
mod strings;

use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSStatusBar, NSVariableStatusItemLength,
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
    if std::env::args().any(|arg| arg == "--dump-menu") {
        return menu_dump::run(mtm, &controller);
    }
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

    // `controller`, `menu` and `status_item` live on this frame until exit:
    // `run` only returns when the app terminates.
    app.run();
}
