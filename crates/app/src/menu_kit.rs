//! Small building blocks shared by every menu: items, titles, status icons.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSFontWeightRegular, NSFontWeightSemibold, NSImage,
    NSImageSymbolConfiguration, NSMenu, NSMenuItem,
};
use objc2_foundation::{NSArray, NSMutableAttributedString, NSRange, NSString};

/// Everything needed to create menu items wired to the controller.
pub struct Kit<'a> {
    pub mtm: MainThreadMarker,
    /// Receiver of every action selector.
    pub target: &'a AnyObject,
    pub symbols: &'a Symbols,
}

impl Kit<'_> {
    /// Clickable item whose `tag` is an index into the controller's data.
    pub fn action(&self, title: &str, selector: Sel, index: usize) -> Retained<NSMenuItem> {
        let item = self.item(title, Some(selector), "");
        item.setTag(index as isize);
        // SAFETY: the target outlives the menu (both owned by the app for its lifetime).
        unsafe { item.setTarget(Some(self.target)) };
        item
    }

    /// Disabled, informational line.
    pub fn label(&self, title: &str) -> Retained<NSMenuItem> {
        let item = self.item(title, None, "");
        item.setEnabled(false);
        item
    }

    pub fn header(&self, title: &str) -> Retained<NSMenuItem> {
        NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(title), self.mtm)
    }

    pub fn separator(&self) -> Retained<NSMenuItem> {
        NSMenuItem::separatorItem(self.mtm)
    }

    /// Enabled item that only opens `submenu`.
    pub fn parent(&self, title: &str, submenu: &NSMenu) -> Retained<NSMenuItem> {
        let item = self.item(title, None, "");
        item.setSubmenu(Some(submenu));
        item
    }

    /// Two-line row: "`lead`  `name`" over `subtitle`, with an icon.
    pub fn row(&self, lead: &str, name: &str, subtitle: &str, icon: Option<&NSImage>, submenu: &NSMenu) -> Retained<NSMenuItem> {
        let row = self.parent("", submenu);
        row.setAttributedTitle(Some(&lead_title(lead, name)));
        if !subtitle.is_empty() {
            row.setSubtitle(Some(&NSString::from_str(subtitle)));
        }
        row.setImage(icon);
        row
    }

    pub fn item(&self, title: &str, selector: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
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

/// "3000  shop" / "1.2 GB  shop": the leading figure in semibold tabular
/// digits so rows read as a column.
pub fn lead_title(lead: &str, name: &str) -> Retained<NSMutableAttributedString> {
    let title = NSMutableAttributedString::from_nsstring(&NSString::from_str(&format!("{lead}  {name}")));
    let size = NSFont::menuFontOfSize(0.0).pointSize();
    // SAFETY: NSFontWeightSemibold is a plain AppKit constant.
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightSemibold });
    // SAFETY: the range is the UTF-16 length of `lead`, a prefix of the
    // string; an NSFont is the value type NSFontAttributeName expects.
    unsafe { title.addAttribute_value_range(NSFontAttributeName, &font, NSRange::new(0, lead.encode_utf16().count())) };
    title
}

/// Status icons, created once and shared by all rows.
pub struct Symbols {
    /// Green dot: listening on localhost only.
    pub local: Option<Retained<NSImage>>,
    /// Orange dot: reachable from the local network.
    pub exposed: Option<Retained<NSImage>>,
    /// Yellow clock: running for days, probably forgotten.
    pub stale: Option<Retained<NSImage>>,
    /// Blue box: Docker container.
    pub container: Option<Retained<NSImage>>,
    /// Grey lock: protected process.
    pub locked: Option<Retained<NSImage>>,
    pub memory: Option<Retained<NSImage>>,
}

impl Symbols {
    pub fn new() -> Self {
        let secondary = NSColor::secondaryLabelColor();
        Self {
            local: symbol("circle.fill", &NSColor::systemGreenColor(), 8.0),
            exposed: symbol("circle.fill", &NSColor::systemOrangeColor(), 8.0),
            stale: symbol("clock.fill", &NSColor::systemYellowColor(), 11.0),
            container: symbol("shippingbox.fill", &NSColor::systemBlueColor(), 11.0),
            locked: symbol("lock.fill", &NSColor::tertiaryLabelColor(), 10.0),
            memory: symbol("memorychip", &secondary, 12.0),
        }
    }
}

fn symbol(name: &str, color: &NSColor, point_size: f64) -> Option<Retained<NSImage>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)?;
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_slice(&[color]));
    // SAFETY: NSFontWeightRegular is a plain AppKit constant.
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(point_size, unsafe { NSFontWeightRegular });
    image.imageWithSymbolConfiguration(&palette.configurationByApplyingConfiguration(&size))
}
