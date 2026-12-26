//! Menu delegate and target of every menu action.
//!
//! Ports and memory are scanned only in `menuNeedsUpdate:`, i.e. when the
//! user opens the menu.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSMenu, NSMenuDelegate, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use repotidy_core::{HeavyProcess, Server, heavy_processes, netif, scan};

use crate::cleanup_window::CleanupWindow;
use crate::menu_builder::{self, Snapshot};
use crate::menu_kit::{Kit, Symbols};
use crate::{actions, system};

/// Processes below this footprint are not worth listing as memory hogs.
const HEAVY_MIN_BYTES: u64 = 300_000_000;
const HEAVY_LIMIT: usize = 8;

pub struct Ivars {
    /// Data behind the currently built menus; row tags index into these.
    pub servers: RefCell<Vec<Server>>,
    pub heavy: RefCell<Vec<HeavyProcess>>,
    pub cleanup: Retained<CleanupWindow>,
    symbols: Symbols,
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
            self.refresh_main(menu);
        }
    }

    impl MenuController {
        #[unsafe(method(openServer:))]
        fn open_server(&self, sender: &NSMenuItem) {
            actions::open_server(self, sender);
        }
        #[unsafe(method(copyUrl:))]
        fn copy_url(&self, sender: &NSMenuItem) {
            actions::copy_url(self, sender, false);
        }
        #[unsafe(method(copyLanUrl:))]
        fn copy_lan_url(&self, sender: &NSMenuItem) {
            actions::copy_url(self, sender, true);
        }
        #[unsafe(method(showQr:))]
        fn show_qr(&self, sender: &NSMenuItem) {
            actions::show_qr(self, sender);
        }
        #[unsafe(method(revealFolder:))]
        fn reveal_folder(&self, sender: &NSMenuItem) {
            actions::reveal_server_folder(self, sender);
        }
        #[unsafe(method(stopServer:))]
        fn stop_server(&self, sender: &NSMenuItem) {
            actions::stop_server(self, sender, false);
        }
        #[unsafe(method(forceStopServer:))]
        fn force_stop_server(&self, sender: &NSMenuItem) {
            actions::stop_server(self, sender, true);
        }
        #[unsafe(method(stopProject:))]
        fn stop_project(&self, sender: &NSMenuItem) {
            actions::stop_project(self, sender);
        }
        #[unsafe(method(stopHeavy:))]
        fn stop_heavy(&self, sender: &NSMenuItem) {
            actions::stop_heavy(self, sender, false);
        }
        #[unsafe(method(forceStopHeavy:))]
        fn force_stop_heavy(&self, sender: &NSMenuItem) {
            actions::stop_heavy(self, sender, true);
        }
        #[unsafe(method(openCleanup:))]
        fn open_cleanup(&self, _sender: &NSMenuItem) {
            self.ivars().cleanup.show();
        }
        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _sender: &NSMenuItem) {
            actions::toggle_login(self);
        }
    }
);

impl MenuController {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            servers: RefCell::default(),
            heavy: RefCell::default(),
            cleanup: CleanupWindow::new(mtm),
            symbols: Symbols::new(),
        });
        // SAFETY: NSObject's init takes no arguments and returns the instance.
        unsafe { msg_send![super(this), init] }
    }

    fn kit(&self) -> Kit<'_> {
        let target: &AnyObject = self;
        Kit { mtm: self.mtm(), target, symbols: &self.ivars().symbols }
    }

    /// Scans ports and memory, then rebuilds the main menu.
    pub fn refresh_main(&self, menu: &NSMenu) {
        let servers = scan();
        let heavy = heavy_processes(HEAVY_MIN_BYTES, HEAVY_LIMIT);
        let ivars = self.ivars();
        let snapshot = Snapshot {
            servers: &servers,
            heavy: &heavy,
            lan: netif::lan_ipv4(),
            cleanup_bytes: ivars.cleanup.total_bytes(),
            launches_at_login: system::launches_at_login(),
        };
        menu_builder::rebuild(&self.kit(), menu, &snapshot);
        *ivars.servers.borrow_mut() = servers;
        *ivars.heavy.borrow_mut() = heavy;
    }
}
