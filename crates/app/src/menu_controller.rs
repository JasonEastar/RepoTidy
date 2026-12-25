//! The one Objective-C object of the app: menu delegate + action target.
//!
//! Scanning happens only in `menuNeedsUpdate:`, i.e. when the user opens the
//! menu. There are no timers, so the idle app sits in the run loop at 0% CPU.

use std::cell::RefCell;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSMenu, NSMenuDelegate, NSMenuItem, NSPasteboard, NSPasteboardTypeString, NSWorkspace};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use repotidy_core::kill::{stop, wait_for_exit};
use repotidy_core::{KillError, Server, Signal, scan};

use crate::menu_builder::{Builder, Symbols};
use crate::{dialogs, strings};

/// How long a server gets to exit after SIGTERM before we offer SIGKILL.
const GRACE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Ivars {
    /// Result of the scan behind the currently built menu; rows index into it.
    servers: RefCell<Vec<Server>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct MenuController;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for MenuController {}

    // SAFETY: NSMenuDelegate has no safety requirements.
    unsafe impl NSMenuDelegate for MenuController {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            let servers = scan();
            let target: &AnyObject = self;
            Builder { mtm: self.mtm(), target, symbols: Symbols::new() }.rebuild(menu, &servers);
            *self.ivars().servers.borrow_mut() = servers;
        }
    }

    impl MenuController {
        #[unsafe(method(openServer:))]
        fn open_server(&self, sender: &NSMenuItem) {
            let Some(server) = self.server_for(sender) else { return };
            if let Some(url) = NSURL::URLWithString(&NSString::from_str(&server.url())) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }

        #[unsafe(method(copyUrl:))]
        fn copy_url(&self, sender: &NSMenuItem) {
            let Some(server) = self.server_for(sender) else { return };
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            // SAFETY: NSPasteboardTypeString is a plain AppKit constant.
            pasteboard.setString_forType(&NSString::from_str(&server.url()), unsafe { NSPasteboardTypeString });
        }

        #[unsafe(method(revealFolder:))]
        fn reveal_folder(&self, sender: &NSMenuItem) {
            let Some(server) = self.server_for(sender) else { return };
            let folder = server.project.map(|project| project.root).or(server.cwd);
            if let Some(folder) = folder {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
                NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_slice(&[&*url]));
            }
        }

        #[unsafe(method(stopServer:))]
        fn stop_server(&self, sender: &NSMenuItem) {
            if let Some(server) = self.server_for(sender) {
                self.confirm_and_stop(&server, false);
            }
        }

        #[unsafe(method(forceStopServer:))]
        fn force_stop_server(&self, sender: &NSMenuItem) {
            if let Some(server) = self.server_for(sender) {
                self.confirm_and_stop(&server, true);
            }
        }
    }
);

impl MenuController {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: NSObject's init takes no arguments and returns the instance.
        unsafe { msg_send![super(this), init] }
    }

    fn server_for(&self, sender: &NSMenuItem) -> Option<Server> {
        let index = usize::try_from(sender.tag()).ok()?;
        self.ivars().servers.borrow().get(index).cloned()
    }

    fn confirm_and_stop(&self, server: &Server, force: bool) {
        let mtm = self.mtm();
        let primary = if force { strings::CONFIRM_FORCE } else { strings::CONFIRM_STOP };
        let confirmed = dialogs::ask(
            mtm,
            &strings::confirm_title(server, force),
            &strings::confirm_body(server, force),
            primary,
            Some(strings::CANCEL),
            true,
        );
        if !confirmed {
            return;
        }
        let signal = if force { Signal::Kill } else { Signal::Terminate };
        if let Err(error) = stop(server, signal) {
            return dialogs::inform(mtm, strings::STOP_FAILED_TITLE, &describe(&error));
        }
        if wait_for_exit(server, GRACE) || force {
            return;
        }
        let escalate = dialogs::ask(
            mtm,
            strings::STILL_RUNNING_TITLE,
            strings::STILL_RUNNING_BODY,
            strings::CONFIRM_FORCE,
            Some(strings::LEAVE_RUNNING),
            true,
        );
        if escalate && let Err(error) = stop(server, Signal::Kill) {
            dialogs::inform(mtm, strings::STOP_FAILED_TITLE, &describe(&error));
        }
    }
}

fn describe(error: &KillError) -> String {
    match error {
        KillError::Blocked(reason) => strings::blocked(*reason).to_owned(),
        KillError::ProcessChanged => strings::PROCESS_CHANGED.to_owned(),
        KillError::Os(os) => os.to_string(),
    }
}
