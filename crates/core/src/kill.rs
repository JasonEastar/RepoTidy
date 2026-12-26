//! Stops a scanned process, re-checking identity and guard rules first.

use std::time::{Duration, Instant};

use crate::guard::{self, Blocked, Subject, Viewer};
use crate::process::ProcessRef;
use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// SIGTERM: lets the server shut down cleanly.
    Terminate,
    /// SIGKILL: immediate, for servers that ignore SIGTERM.
    Kill,
}

#[derive(Debug)]
pub enum KillError {
    Blocked(Blocked),
    /// The pid now belongs to a different process than the one scanned.
    ProcessChanged,
    Os(std::io::Error),
}

/// True while the exact process seen by the scan is still running.
pub fn is_running(server: ProcessRef) -> bool {
    sys::bsd_info(server.pid).is_some_and(|info| info.started_at == server.started_at && !info.zombie)
}

/// Sends `signal` to the server's process. Ok(()) if it already exited.
///
/// The scan result may be stale by the time the user confirms, so the pid is
/// matched against its start time again (pid reuse) and the guard re-run.
pub fn stop(server: ProcessRef, signal: Signal) -> Result<(), KillError> {
    let Some(info) = sys::bsd_info(server.pid) else {
        return Ok(());
    };
    if info.started_at != server.started_at {
        return Err(KillError::ProcessChanged);
    }
    let viewer = Viewer { pid: sys::current_pid(), uid: sys::current_uid() };
    let exe = sys::exe_path(server.pid);
    let subject = Subject { pid: server.pid, uid: info.uid, exe: exe.as_deref() };
    if let Some(reason) = guard::check(&subject, &viewer) {
        return Err(KillError::Blocked(reason));
    }
    let signal = match signal {
        Signal::Terminate => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    };
    sys::send_signal(server.pid, signal).map_err(KillError::Os)
}

/// Polls until the process is gone or `timeout` passes. True if it exited.
pub fn wait_for_exit(server: ProcessRef, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !is_running(server) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
