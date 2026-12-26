//! One row of the cleanup list: checkbox, name, details, size, Finder button.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions as Mask, NSBezelStyle, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSFontWeightMedium, NSFontWeightRegular, NSImage, NSTextAlignment, NSView,
};
use objc2_foundation::NSString;

use crate::cleanup_view::{ROW_HEIGHT, button, checkbox, label, rect};
use crate::strings;

/// What one row shows.
pub struct Row<'a> {
    pub id: u64,
    pub name: &'a str,
    pub subtitle: &'a str,
    pub size: &'a str,
    pub selected: bool,
    pub locked: bool,
}

pub fn row(mtm: MainThreadMarker, target: &AnyObject, width: f64, row: &Row) -> Retained<NSView> {
    let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, width, ROW_HEIGHT));
    let tag = row.id as isize;

    let check = checkbox(mtm, "", target, sel!(toggleItem:));
    check.setFrame(rect(4.0, (ROW_HEIGHT - 18.0) / 2.0, 18.0, 18.0));
    check.setTag(tag);
    check.setState(if row.selected && !row.locked { NSControlStateValueOn } else { NSControlStateValueOff });
    check.setEnabled(!row.locked);
    check.setAccessibilityLabel(Some(&NSString::from_str(row.name)));

    let reveal = button(mtm, "", target, sel!(revealItem:));
    let hint = NSString::from_str(strings::REVEAL_FOLDER);
    reveal.setImage(NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str("folder"), Some(&hint)).as_deref());
    reveal.setBezelStyle(NSBezelStyle::AccessoryBarAction);
    reveal.setBordered(false);
    reveal.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    reveal.setToolTip(Some(&hint));
    reveal.setFrame(rect(width - 28.0, (ROW_HEIGHT - 22.0) / 2.0, 24.0, 22.0));
    reveal.setAutoresizingMask(Mask::ViewMinXMargin);
    reveal.setTag(tag);

    let size = label(mtm, row.size, rect(width - 122.0, (ROW_HEIGHT - 18.0) / 2.0, 86.0, 18.0), Mask::ViewMinXMargin);
    size.setAlignment(NSTextAlignment::Right);
    // SAFETY: font weights are plain AppKit constants.
    let (medium, regular) = unsafe { (NSFontWeightMedium, NSFontWeightRegular) };
    size.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(13.0, medium)));

    let text_width = width - 30.0 - 130.0;
    let name = label(mtm, row.name, rect(30.0, 23.0, text_width, 18.0), Mask::ViewWidthSizable);
    name.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, medium)));
    let subtitle = label(mtm, row.subtitle, rect(30.0, 6.0, text_width, 16.0), Mask::ViewWidthSizable);
    subtitle.setFont(Some(&NSFont::systemFontOfSize_weight(11.0, regular)));
    subtitle.setTextColor(Some(&NSColor::secondaryLabelColor()));
    subtitle.setToolTip(Some(&NSString::from_str(row.subtitle)));
    if row.locked {
        name.setTextColor(Some(&NSColor::secondaryLabelColor()));
    }

    let subviews: [&NSView; 5] = [&check, &name, &subtitle, &size, &reveal];
    for subview in subviews {
        view.addSubview(subview);
    }
    view
}
