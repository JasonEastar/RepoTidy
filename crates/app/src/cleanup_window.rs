//! Controller of the cleanup window: scans, lists, and trashes folders.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSButton, NSControlStateValueOff, NSControlStateValueOn, NSControlTextEditingDelegate,
    NSSegmentedControl, NSTableColumn, NSTableView, NSTableViewDataSource, NSTableViewDelegate, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSDefaultRunLoopMode, NSInteger, NSObject, NSObjectProtocol, NSRunLoop, NSString, NSTimer,
};
use repotidy_core::{classify, format, scan};

use crate::cleanup_row::{self, Row};
use crate::cleanup_state::{Category, CleanItem, CleanupState, Running};
use crate::cleanup_view::{self, Widgets};
use crate::{cleanup_trash, menu_text, strings, system};

/// How often scan results are pulled into the window.
const TICK_SECS: f64 = 0.25;

#[derive(Default)]
pub struct Ivars {
    state: RefCell<CleanupState>,
    category: Cell<Category>,
    /// Item ids in table order.
    rows: RefCell<Vec<u64>>,
    /// Projects with a running server are locked.
    running: RefCell<Running>,
    /// Built on first use, so an app that never cleans pays nothing for it.
    widgets: OnceCell<Widgets>,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct CleanupWindow;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for CleanupWindow {}
    // SAFETY: no methods implemented; required by NSTableViewDelegate.
    unsafe impl NSControlTextEditingDelegate for CleanupWindow {}

    // SAFETY: the signature matches the protocol.
    unsafe impl NSTableViewDataSource for CleanupWindow {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &NSTableView) -> NSInteger {
            self.ivars().rows.borrow().len() as NSInteger
        }
    }

    // SAFETY: the signature matches the protocol.
    unsafe impl NSTableViewDelegate for CleanupWindow {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for_row(&self, table: &NSTableView, column: Option<&NSTableColumn>, row: NSInteger) -> Option<Retained<NSView>> {
            self.row_view(column.map_or(table.frame().size.width, |column| column.width()), row)
        }
    }

    impl CleanupWindow {
        #[unsafe(method(tabChanged:))]
        fn tab_changed(&self, sender: &NSSegmentedControl) {
            let index = usize::try_from(sender.selectedSegment()).unwrap_or(0);
            self.select_tab(Category::ALL[index.min(Category::ALL.len() - 1)]);
        }
        #[unsafe(method(rescan:))]
        fn rescan(&self, _sender: &NSButton) {
            self.start_scan(None);
        }
        #[unsafe(method(toggleItem:))]
        fn toggle_item(&self, sender: &NSButton) {
            self.ivars().state.borrow_mut().set_selected(sender.tag() as u64, sender.state() == NSControlStateValueOn);
            self.refresh_footer();
        }
        #[unsafe(method(toggleAll:))]
        fn toggle_all(&self, sender: &NSButton) {
            self.select_all(sender.state() == NSControlStateValueOn);
        }
        #[unsafe(method(selectStale:))]
        fn select_stale(&self, _sender: &NSButton) {
            self.pick_stale();
        }
        #[unsafe(method(revealItem:))]
        fn reveal_item(&self, sender: &NSButton) {
            let path = self.ivars().state.borrow().item(sender.tag() as u64).map(|item| item.path.clone());
            if let Some(path) = path {
                system::reveal_in_finder(&path);
            }
        }
        #[unsafe(method(trashSelected:))]
        fn trash_selected(&self, _sender: &NSButton) {
            cleanup_trash::confirm_and_trash(self);
        }
        #[unsafe(method(grantAccess:))]
        fn grant_access(&self, _sender: &NSButton) {
            system::open_url(system::FILES_PRIVACY_SETTINGS);
        }
        #[unsafe(method(scanTick:))]
        fn scan_tick(&self, _timer: &NSTimer) {
            self.pull_results();
        }
    }
);

/// Where servers currently run from. Editors and CLI sessions also listen, but
/// on ports handed out by the system: having one open must not lock a project.
fn running_now() -> Running {
    let mut running = Running::default();
    for server in scan().into_iter().filter(|server| !classify::is_ephemeral(server.port)) {
        running.folders.extend(server.cwd);
        running.projects.extend(server.project.filter(|project| project.marked).map(|project| project.root));
    }
    running
}

impl CleanupWindow {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: NSObject's init takes no arguments and returns the instance.
        unsafe { msg_send![super(this), init] }
    }

    /// Bytes found by the last scan; 0 before the first one.
    pub fn total_bytes(&self) -> u64 {
        self.ivars().state.borrow().total_bytes()
    }

    pub fn with_state(&self, read: impl FnOnce(&CleanupState)) {
        read(&self.ivars().state.borrow());
    }

    pub fn widgets(&self) -> &Widgets {
        self.ivars().widgets.get_or_init(|| {
            let target: &AnyObject = self;
            let widgets = cleanup_view::build(self.mtm(), target);
            // SAFETY: the table only keeps weak references, and the app holds
            // this controller for its whole run.
            unsafe {
                widgets.table.setDataSource(Some(ProtocolObject::from_ref(self)));
                widgets.table.setDelegate(Some(ProtocolObject::from_ref(self)));
            }
            widgets
        })
    }

    /// Brings the window up, scanning if results are missing or old.
    pub fn show(&self) {
        let widgets = self.widgets();
        let needs_scan = self.ivars().state.borrow().needs_scan();
        if needs_scan {
            self.start_scan(None);
        } else {
            self.refresh_running();
            self.refresh();
        }
        NSApplication::sharedApplication(self.mtm()).activate();
        widgets.window.makeKeyAndOrderFront(None);
    }

    /// Scans `roots`, or every project folder of the machine.
    pub fn start_scan(&self, roots: Option<Vec<PathBuf>>) {
        let ivars = self.ivars();
        self.refresh_running();
        ivars.state.borrow_mut().start(roots, std::env::home_dir());
        self.refresh();
        if ivars.timer.borrow().is_some() {
            return;
        }
        // SAFETY: `scanTick:` takes the timer as its only argument. The timer
        // retains this object until it is invalidated in `pull_results`.
        let timer = unsafe {
            NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(TICK_SECS, self, sel!(scanTick:), None, true)
        };
        // Default mode only: rows must not be replaced under a pressed
        // checkbox or behind an open confirmation.
        // SAFETY: NSDefaultRunLoopMode is a plain Foundation constant.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSDefaultRunLoopMode) };
        *ivars.timer.borrow_mut() = Some(timer);
    }

    fn pull_results(&self) {
        let ivars = self.ivars();
        let changed = ivars.state.borrow_mut().poll();
        if changed {
            self.refresh();
        }
        let scanning = ivars.state.borrow().is_scanning();
        if !scanning && let Some(timer) = ivars.timer.borrow_mut().take() {
            timer.invalidate();
            system::release_free_memory();
        }
    }

    /// Blocks until the scan is done. For the command-line diagnostics.
    pub fn finish_scan(&self) {
        self.ivars().state.borrow_mut().wait();
        self.pull_results();
        self.refresh();
    }

    pub fn select_tab(&self, category: Category) {
        self.ivars().category.set(category);
        let index = Category::ALL.iter().position(|&tab| tab == category).unwrap_or(0);
        self.widgets().tabs.setSelectedSegment(index as NSInteger);
        self.refresh();
        self.widgets().table.scrollRowToVisible(0);
    }

    pub fn pick_stale(&self) {
        let ivars = self.ivars();
        ivars.state.borrow_mut().select_stale(ivars.category.get(), &ivars.running.borrow());
        self.refresh();
    }

    fn select_all(&self, selected: bool) {
        let rows = self.ivars().rows.borrow().clone();
        let mut state = self.ivars().state.borrow_mut();
        rows.iter().for_each(|&id| state.set_selected(id, selected));
        drop(state);
        self.refresh();
    }

    /// Redraws tabs, rows and footer from the current state.
    pub fn refresh(&self) {
        let ivars = self.ivars();
        let widgets = self.widgets();
        let state = ivars.state.borrow();
        for (index, category) in Category::ALL.into_iter().enumerate() {
            let bytes: u64 = state.in_category(category).map(|item| item.bytes).sum();
            widgets.tabs.setLabel_forSegment(&NSString::from_str(&strings::tab(index, bytes)), index as NSInteger);
        }
        widgets.tabs.sizeToFit();

        let rows: Vec<u64> = state.in_category(ivars.category.get()).map(|item| item.id).collect();
        let scanning = state.is_scanning();
        let empty = if !rows.is_empty() { "" } else if scanning {
            strings::SCANNING
        } else if !state.denied().is_empty() {
            strings::NOT_ALL_READABLE
        } else {
            strings::NOTHING_TO_CLEAN
        };
        drop(state);
        *ivars.rows.borrow_mut() = rows;
        widgets.empty.setStringValue(&NSString::from_str(empty));
        widgets.rescan.setEnabled(!scanning);
        // SAFETY: the sender argument is optional.
        unsafe {
            if scanning { widgets.spinner.startAnimation(None) } else { widgets.spinner.stopAnimation(None) }
        }
        widgets.table.reloadData();
        self.refresh_footer();
    }

    /// Looks again for servers whose projects must be left alone.
    pub fn refresh_running(&self) {
        *self.ivars().running.borrow_mut() = running_now();
    }

    pub fn is_locked(&self, item: &CleanItem) -> bool {
        item.is_locked(&self.ivars().running.borrow())
    }

    pub fn category(&self) -> Category {
        self.ivars().category.get()
    }

    pub fn forget(&self, item: &CleanItem) {
        self.ivars().state.borrow_mut().remove(&item.path);
    }

    /// What "move to Trash" would act on right now.
    pub fn selection(&self) -> Vec<CleanItem> {
        let ivars = self.ivars();
        ivars.state.borrow().selection(ivars.category.get(), &ivars.running.borrow())
    }

    fn refresh_footer(&self) {
        let ivars = self.ivars();
        let widgets = self.widgets();
        let selection = self.selection();
        let state = ivars.state.borrow();
        let running = ivars.running.borrow();
        let selectable = state.in_category(ivars.category.get()).filter(|item| !item.is_locked(&running)).count();

        let stale = state.in_category(ivars.category.get()).any(|item| item.is_stale() && !item.is_locked(&running));
        widgets.select_stale.setEnabled(stale);

        let denied = !state.denied().is_empty() && selection.is_empty();
        let status = if !selection.is_empty() {
            strings::selected(selection.len(), &format::bytes(selection.iter().map(|item| item.bytes).sum()))
        } else if denied {
            let folders: Vec<_> = state.denied().iter().map(|folder| menu_text::short_path(folder)).collect();
            strings::denied(&folders.join(", "))
        } else if state.is_scanning() {
            strings::SCANNING.to_owned()
        } else {
            strings::found(state.in_category(ivars.category.get()).count())
        };
        widgets.status.setStringValue(&NSString::from_str(&status));
        widgets.status.setToolTip(Some(&NSString::from_str(&status)));
        widgets.grant.setHidden(!denied);
        widgets.trash.setHidden(denied);
        widgets.trash.setEnabled(!selection.is_empty());
        widgets.select_all.setEnabled(selectable > 0);
        let all = selectable > 0 && selection.len() == selectable;
        widgets.select_all.setState(if all { NSControlStateValueOn } else { NSControlStateValueOff });
    }

    fn row_view(&self, width: f64, row: NSInteger) -> Option<Retained<NSView>> {
        let ivars = self.ivars();
        let id = *ivars.rows.borrow().get(usize::try_from(row).ok()?)?;
        let state = ivars.state.borrow();
        let item = state.item(id)?;
        let locked = item.is_locked(&ivars.running.borrow());
        let mut subtitle = menu_text::clean_subtitle(item);
        if locked {
            subtitle = format!("{} · {subtitle}", strings::LOCKED);
        }
        let target: &AnyObject = self;
        let content = Row {
            id,
            name: &menu_text::clean_name(item),
            subtitle: &subtitle,
            size: &format::bytes(item.bytes),
            selected: state.is_selected(id),
            locked,
        };
        Some(cleanup_row::row(self.mtm(), target, width, &content))
    }
}
