//! Builds the cleanup window. Layout only: no state, no logic.
//!
//! ```text
//! [ node_modules 8 GB | Build 3 GB | Cache 18 GB ]            (spinner) [Quét lại]
//! ☐ shop                                                     1.3 GB   (folder)
//!   3 tháng không đụng · ~/code/shop
//! …
//! ☐ Chọn tất cả  [Chọn dự án cũ]  Đã chọn 2 mục · 2.1 GB  [Chuyển vào Thùng rác]
//! ```

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions as Mask, NSBackingStoreType, NSButton, NSColor, NSControlSize, NSLineBreakMode,
    NSProgressIndicator, NSProgressIndicatorStyle, NSScrollView, NSSegmentSwitchTracking, NSSegmentedControl,
    NSTableColumn, NSTableColumnResizingOptions, NSTableView, NSTableViewColumnAutoresizingStyle,
    NSTableViewSelectionHighlightStyle, NSTableViewStyle, NSTextAlignment, NSTextField, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};

use crate::cleanup_state::STALE_DAYS;
use crate::strings;

const WIDTH: f64 = 720.0;
const HEIGHT: f64 = 560.0;
const BAR: f64 = 52.0;
const MARGIN: f64 = 16.0;
pub const ROW_HEIGHT: f64 = 46.0;

pub struct Widgets {
    pub window: Retained<NSWindow>,
    pub tabs: Retained<NSSegmentedControl>,
    pub spinner: Retained<NSProgressIndicator>,
    pub rescan: Retained<NSButton>,
    pub table: Retained<NSTableView>,
    /// Shown over the table when it has no rows.
    pub empty: Retained<NSTextField>,
    pub select_all: Retained<NSButton>,
    pub select_stale: Retained<NSButton>,
    pub status: Retained<NSTextField>,
    pub grant: Retained<NSButton>,
    pub trash: Retained<NSButton>,
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

pub fn label(mtm: MainThreadMarker, text: &str, frame: NSRect, mask: Mask) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFrame(frame);
    label.setAutoresizingMask(mask);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    label
}

pub fn button(mtm: MainThreadMarker, title: &str, target: &AnyObject, action: Sel) -> Retained<NSButton> {
    // SAFETY: `target` implements `action` with the `(id sender)` signature.
    unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), mtm) }
}

pub fn checkbox(mtm: MainThreadMarker, title: &str, target: &AnyObject, action: Sel) -> Retained<NSButton> {
    // SAFETY: as above.
    unsafe { NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), mtm) }
}

/// Creates the window with every control wired to `target`.
pub fn build(mtm: MainThreadMarker, target: &AnyObject) -> Widgets {
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
    // SAFETY: releasedWhenClosed is turned off right below; we own the window.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect(0.0, 0.0, WIDTH, HEIGHT),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: the window is kept alive by the returned `Retained`.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(strings::CLEANUP_WINDOW));
    window.setContentMinSize(NSSize::new(WIDTH, 320.0));
    window.center();
    let content = window.contentView().expect("a titled window has a content view");

    // Header: tabs on the left, rescan on the right.
    let names: Vec<_> = strings::TABS.iter().map(|name| NSString::from_str(name)).collect();
    // SAFETY: `target` implements tabChanged:.
    let tabs = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &NSArray::from_retained_slice(&names),
            NSSegmentSwitchTracking::SelectOne,
            Some(target),
            Some(sel!(tabChanged:)),
            mtm,
        )
    };
    tabs.setSelectedSegment(0);
    tabs.setFrameOrigin(NSPoint::new(MARGIN, HEIGHT - BAR + 14.0));
    tabs.setAutoresizingMask(Mask::ViewMinYMargin | Mask::ViewMaxXMargin);

    let rescan = button(mtm, strings::RESCAN, target, sel!(rescan:));
    let size = rescan.frame().size;
    rescan.setFrameOrigin(NSPoint::new(WIDTH - MARGIN - size.width, HEIGHT - BAR + 12.0));
    rescan.setAutoresizingMask(Mask::ViewMinYMargin | Mask::ViewMinXMargin);

    let spinner = NSProgressIndicator::new(mtm);
    spinner.setStyle(NSProgressIndicatorStyle::Spinning);
    spinner.setControlSize(NSControlSize::Small);
    spinner.setDisplayedWhenStopped(false);
    spinner.setFrame(rect(WIDTH - MARGIN - size.width - 26.0, HEIGHT - BAR + 18.0, 16.0, 16.0));
    spinner.setAutoresizingMask(Mask::ViewMinYMargin | Mask::ViewMinXMargin);

    // List.
    let list_frame = rect(0.0, BAR, WIDTH, HEIGHT - 2.0 * BAR);
    let table = NSTableView::new(mtm);
    table.setHeaderView(None);
    table.setRowHeight(ROW_HEIGHT);
    table.setStyle(NSTableViewStyle::Inset);
    table.setUsesAlternatingRowBackgroundColors(true);
    table.setSelectionHighlightStyle(NSTableViewSelectionHighlightStyle::None);
    table.setColumnAutoresizingStyle(NSTableViewColumnAutoresizingStyle::UniformColumnAutoresizingStyle);
    let column = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &NSString::from_str("item"));
    column.setResizingMask(NSTableColumnResizingOptions::AutoresizingMask);
    table.addTableColumn(&column);
    let scroll = NSScrollView::new(mtm);
    scroll.setFrame(list_frame);
    scroll.setAutoresizingMask(Mask::ViewWidthSizable | Mask::ViewHeightSizable);
    scroll.setHasVerticalScroller(true);
    scroll.setDocumentView(Some(&table));
    table.sizeLastColumnToFit();

    let empty = label(mtm, "", rect(MARGIN, HEIGHT / 2.0 - 10.0, WIDTH - 2.0 * MARGIN, 20.0), Mask::ViewWidthSizable | Mask::ViewMinYMargin | Mask::ViewMaxYMargin);
    empty.setAlignment(NSTextAlignment::Center);
    empty.setTextColor(Some(&NSColor::secondaryLabelColor()));

    // Footer: select all, status, the one button that matters.
    let select_all = checkbox(mtm, strings::SELECT_ALL, target, sel!(toggleAll:));
    let all_width = select_all.frame().size.width;
    select_all.setFrameOrigin(NSPoint::new(MARGIN + 4.0, 17.0));

    let trash = button(mtm, strings::CONFIRM_TRASH, target, sel!(trashSelected:));
    trash.setHasDestructiveAction(true);
    let trash_size = trash.frame().size;
    let trash_x = WIDTH - MARGIN - trash_size.width;
    trash.setFrameOrigin(NSPoint::new(trash_x, 10.0));
    trash.setAutoresizingMask(Mask::ViewMinXMargin);

    let grant = button(mtm, strings::GRANT_ACCESS, target, sel!(grantAccess:));
    // Takes the place of the Trash button while there is nothing to trash.
    grant.setFrameOrigin(NSPoint::new(WIDTH - MARGIN - grant.frame().size.width, 10.0));
    grant.setAutoresizingMask(Mask::ViewMinXMargin);
    grant.setHidden(true);

    let select_stale = button(mtm, &strings::select_stale(STALE_DAYS), target, sel!(selectStale:));
    let stale_x = MARGIN + 4.0 + all_width + 14.0;
    select_stale.setFrameOrigin(NSPoint::new(stale_x, 10.0));

    let status_x = stale_x + select_stale.frame().size.width + 12.0;
    let status = label(mtm, "", rect(status_x, 15.0, trash_x - status_x - 12.0, 18.0), Mask::ViewWidthSizable);
    status.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let subviews: [&NSView; 10] =
        [&tabs, &spinner, &rescan, &scroll, &empty, &select_all, &select_stale, &status, &grant, &trash];
    for view in subviews {
        content.addSubview(view);
    }
    Widgets { window, tabs, spinner, rescan, table, empty, select_all, select_stale, status, grant, trash }
}
