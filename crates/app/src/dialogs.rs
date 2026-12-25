//! Native confirmation and error alerts.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication};
use objc2_foundation::NSString;

/// Shows a modal alert. True when the first (primary) button was chosen.
///
/// `destructive` paints the primary button as destructive and makes Cancel the
/// default, so a stray Return never kills anything.
pub fn ask(mtm: MainThreadMarker, title: &str, body: &str, primary: &str, cancel: Option<&str>, destructive: bool) -> bool {
    // A menu bar app is never frontmost: without this the alert opens behind
    // whatever the user was working in.
    NSApplication::sharedApplication(mtm).activate();

    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(body));
    alert.setAlertStyle(if destructive { NSAlertStyle::Warning } else { NSAlertStyle::Informational });
    let primary_button = alert.addButtonWithTitle(&NSString::from_str(primary));
    if let Some(cancel) = cancel {
        let cancel_button = alert.addButtonWithTitle(&NSString::from_str(cancel));
        if destructive {
            primary_button.setHasDestructiveAction(true);
            primary_button.setKeyEquivalent(&NSString::from_str(""));
            cancel_button.setKeyEquivalent(&NSString::from_str("\r"));
        }
    }
    alert.runModal() == NSAlertFirstButtonReturn
}

pub fn inform(mtm: MainThreadMarker, title: &str, body: &str) {
    ask(mtm, title, body, crate::strings::OK, None, false);
}
