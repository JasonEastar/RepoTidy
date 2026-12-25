//! Turns a scan result into native NSMenu items.
//!
//! Each row carries its index into the scan result as `tag`; the controller
//! maps it back to the `Server` when an action fires.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSColor, NSEventModifierFlags, NSFont, NSFontAttributeName, NSFontWeightRegular, NSFontWeightSemibold, NSImage,
    NSImageSymbolConfiguration, NSMenu, NSMenuItem,
};
use objc2_foundation::{NSArray, NSMutableAttributedString, NSRange, NSString};
use repotidy_core::Server;

use crate::{menu_text, strings};

/// Rows beyond this many get no number shortcut.
const MAX_SHORTCUTS: usize = 9;

/// Dev servers get a second line of details; the long tail of other ports
/// stays one line each so the list remains scannable.
#[derive(Clone, Copy)]
enum Density {
    Detailed,
    Compact,
}

pub struct Builder<'a> {
    pub mtm: MainThreadMarker,
    /// Receiver of every action selector.
    pub target: &'a AnyObject,
    pub symbols: Symbols,
}

impl Builder<'_> {
    /// Replaces the whole menu content. Called right before the menu opens.
    pub fn rebuild(&self, menu: &NSMenu, servers: &[Server]) {
        menu.removeAllItems();
        let (dev, others): (Vec<_>, Vec<_>) = servers.iter().enumerate().partition(|(_, s)| s.is_dev_server());

        if dev.is_empty() {
            menu.addItem(&self.label(strings::EMPTY));
        } else {
            menu.addItem(&NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(strings::SECTION_DEV), self.mtm));
            for (position, (index, server)) in dev.iter().enumerate() {
                let shortcut = (position < MAX_SHORTCUTS).then(|| (position + 1).to_string());
                menu.addItem(&self.server_row(*index, server, shortcut.as_deref(), Density::Detailed));
            }
        }

        if !others.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(self.mtm));
            let submenu = NSMenu::new(self.mtm);
            for (index, server) in &others {
                submenu.addItem(&self.server_row(*index, server, None, Density::Compact));
            }
            let item = self.label(&strings::others(others.len()));
            item.setEnabled(true);
            item.setSubmenu(Some(&submenu));
            menu.addItem(&item);
        }

        menu.addItem(&NSMenuItem::separatorItem(self.mtm));
        let quit = self.item(strings::QUIT, Some(sel!(terminate:)), "q");
        // SAFETY: nil target routes terminate: up the responder chain to NSApp.
        unsafe { quit.setTarget(None) };
        menu.addItem(&quit);
    }

    /// One server. The submenu holds every action; the row also carries the
    /// open action for AppKit versions that deliver clicks on submenu parents.
    fn server_row(&self, index: usize, server: &Server, shortcut: Option<&str>, density: Density) -> Retained<NSMenuItem> {
        let row = self.action(strings::OPEN_BROWSER, sel!(openServer:), index);
        row.setAttributedTitle(Some(&row_title(server)));
        let details = NSString::from_str(&menu_text::subtitle(server));
        match density {
            Density::Detailed => row.setSubtitle(Some(&details)),
            Density::Compact => row.setToolTip(Some(&details)),
        }
        row.setImage(self.symbols.for_server(server));
        row.setSubmenu(Some(&self.server_submenu(index, server, shortcut)));
        row
    }

    /// `shortcut` goes on "open in browser" here rather than on the parent
    /// row: AppKit does not reliably dispatch actions or key equivalents of
    /// an item that owns a submenu.
    fn server_submenu(&self, index: usize, server: &Server, shortcut: Option<&str>) -> Retained<NSMenu> {
        let menu = NSMenu::new(self.mtm);
        let open = self.action(strings::OPEN_BROWSER, sel!(openServer:), index);
        if let Some(key) = shortcut {
            open.setKeyEquivalent(&NSString::from_str(key));
            open.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
        }
        menu.addItem(&open);
        menu.addItem(&self.action(strings::COPY_URL, sel!(copyUrl:), index));
        if server.cwd.as_ref().is_some_and(|cwd| cwd.parent().is_some()) {
            menu.addItem(&self.action(strings::REVEAL_FOLDER, sel!(revealFolder:), index));
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm));
        match server.blocked {
            Some(reason) => menu.addItem(&self.label(strings::blocked(reason))),
            None => {
                menu.addItem(&self.action(strings::STOP, sel!(stopServer:), index));
                // Holding Option swaps the item above for the forceful variant.
                let force = self.action(strings::FORCE_STOP, sel!(forceStopServer:), index);
                force.setAlternate(true);
                force.setKeyEquivalentModifierMask(NSEventModifierFlags::Option);
                menu.addItem(&force);
            }
        }
        menu.addItem(&self.label(&menu_text::process_line(server)));
        menu
    }

    fn action(&self, title: &str, selector: Sel, index: usize) -> Retained<NSMenuItem> {
        let item = self.item(title, Some(selector), "");
        item.setTag(index as isize);
        // SAFETY: the target outlives the menu (both owned by the app for its lifetime).
        unsafe { item.setTarget(Some(self.target)) };
        item
    }

    /// Disabled, informational line.
    fn label(&self, title: &str) -> Retained<NSMenuItem> {
        let item = self.item(title, None, "");
        item.setEnabled(false);
        item
    }

    fn item(&self, title: &str, selector: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
        // SAFETY: selectors passed here are implemented by the target with the
        // standard `(id sender)` action signature.
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm),
                &NSString::from_str(title),
                selector,
                &NSString::from_str(key),
            )
        }
    }
}

/// "3000  shop": the port in semibold tabular digits so rows line up.
fn row_title(server: &Server) -> Retained<NSMutableAttributedString> {
    let port = server.port.to_string();
    let text = format!("{port}  {}", server.display_name());
    let title = NSMutableAttributedString::from_nsstring(&NSString::from_str(&text));
    let size = NSFont::menuFontOfSize(0.0).pointSize();
    // SAFETY: NSFontWeightSemibold is a plain AppKit constant.
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightSemibold });
    // SAFETY: the range covers ASCII digits at the start of the string; an
    // NSFont is the value type NSFontAttributeName expects.
    unsafe { title.addAttribute_value_range(NSFontAttributeName, &font, NSRange::new(0, port.len())) };
    title
}

/// Status icons, created once per rebuild and shared by all rows.
/// Green dot = local only, orange dot = reachable from the LAN, lock = protected.
pub struct Symbols {
    local: Option<Retained<NSImage>>,
    exposed: Option<Retained<NSImage>>,
    locked: Option<Retained<NSImage>>,
}

impl Symbols {
    pub fn new() -> Self {
        Self {
            local: symbol("circle.fill", &NSColor::systemGreenColor()),
            exposed: symbol("circle.fill", &NSColor::systemOrangeColor()),
            locked: symbol("lock.fill", &NSColor::tertiaryLabelColor()),
        }
    }

    fn for_server(&self, server: &Server) -> Option<&NSImage> {
        match (server.blocked, server.exposed) {
            (Some(_), _) => self.locked.as_deref(),
            (None, true) => self.exposed.as_deref(),
            (None, false) => self.local.as_deref(),
        }
    }
}

fn symbol(name: &str, color: &NSColor) -> Option<Retained<NSImage>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)?;
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_slice(&[color]));
    // SAFETY: NSFontWeightRegular is a plain AppKit constant.
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(8.0, unsafe { NSFontWeightRegular });
    image.imageWithSymbolConfiguration(&palette.configurationByApplyingConfiguration(&size))
}
