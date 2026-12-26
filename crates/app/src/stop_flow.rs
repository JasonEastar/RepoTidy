//! Confirm-then-stop flows for processes and containers.

use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use repotidy_core::docker::{self, Container};
use repotidy_core::kill::{stop, wait_for_exit};
use repotidy_core::{KillError, ProcessRef, Signal};

use crate::{dialogs, strings};

/// How long a process gets to exit after SIGTERM before we offer SIGKILL.
const GRACE: Duration = Duration::from_secs(2);

/// What the confirmation dialog says about the thing being stopped.
pub struct Target {
    pub process: ProcessRef,
    /// Completes "Tắt …?", e.g. "shop trên cổng 3000".
    pub what: String,
    /// Process name, pid, folder.
    pub detail: String,
}

/// Asks, sends SIGTERM (or SIGKILL when `force`), and offers to escalate if
/// the process ignores a polite request.
pub fn confirm_and_stop(mtm: MainThreadMarker, target: &Target, force: bool) {
    let mut body = target.detail.clone();
    if force {
        body.push_str(&format!("\n\n{}", strings::FORCE_NOTE));
    }
    let primary = if force { strings::CONFIRM_FORCE } else { strings::CONFIRM_STOP };
    if !dialogs::ask(mtm, &strings::stop_title(&target.what, force), &body, primary, Some(strings::CANCEL), true) {
        return;
    }
    let signal = if force { Signal::Kill } else { Signal::Terminate };
    if let Err(error) = stop(target.process, signal) {
        return dialogs::inform(mtm, strings::STOP_FAILED_TITLE, &describe(&error));
    }
    if force || wait_for_exit(target.process, GRACE) {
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
    if escalate && let Err(error) = stop(target.process, Signal::Kill) {
        dialogs::inform(mtm, strings::STOP_FAILED_TITLE, &describe(&error));
    }
}

/// One confirmation, then SIGTERM to every process. Never escalates on its
/// own: stubborn ones are reported so the user can force them one by one.
pub fn confirm_and_stop_all(mtm: MainThreadMarker, title: &str, detail: &str, processes: &[ProcessRef]) {
    if !dialogs::ask(mtm, title, detail, strings::CONFIRM_STOP, Some(strings::CANCEL), true) {
        return;
    }
    let failures: Vec<String> =
        processes.iter().filter_map(|&process| stop(process, Signal::Terminate).err()).map(|error| describe(&error)).collect();
    if !failures.is_empty() {
        return dialogs::inform(mtm, strings::STOP_FAILED_TITLE, &failures.join("\n"));
    }
    let stubborn = processes.iter().filter(|&&process| !wait_for_exit(process, GRACE)).count();
    if stubborn > 0 {
        dialogs::inform(mtm, strings::STILL_RUNNING_TITLE, &strings::still_running(stubborn));
    }
}

/// Asks, then tells Docker to stop the container on a worker thread: the
/// daemon takes seconds and the menu bar must not freeze meanwhile.
pub fn confirm_and_stop_container(mtm: MainThreadMarker, container: &Container) {
    let body = format!("{}\n\n{}", container.image, strings::CONTAINER_BODY);
    if !dialogs::ask(mtm, &strings::container_title(&container.name), &body, strings::CONFIRM_STOP, Some(strings::CANCEL), true) {
        return;
    }
    let id = container.id.clone();
    std::thread::spawn(move || {
        if let Err(error) = docker::stop(std::env::home_dir().as_deref(), &id) {
            DispatchQueue::main().exec_async(move || {
                let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
                dialogs::inform(mtm, strings::STOP_FAILED_TITLE, &error.to_string());
            });
        }
    });
}

fn describe(error: &KillError) -> String {
    match error {
        KillError::Blocked(reason) => strings::blocked(*reason).to_owned(),
        KillError::ProcessChanged => strings::PROCESS_CHANGED.to_owned(),
        KillError::Os(os) => os.to_string(),
    }
}
