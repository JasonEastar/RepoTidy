//! One-shot scan of listening TCP ports and the processes behind them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::classify;
use crate::guard::{self, Blocked, Subject, Viewer};
use crate::project::{self, Project};
use crate::sys;

/// A listening TCP port and what is known about its owner.
#[derive(Debug, Clone)]
pub struct Server {
    pub port: u16,
    pub pid: i32,
    pub process_name: String,
    /// Set when the process runs from a real project folder.
    pub project: Option<Project>,
    pub cwd: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    /// Physical footprint, bytes (Activity Monitor's "Memory").
    pub memory_bytes: Option<u64>,
    /// Process start, seconds since the Unix epoch. Also guards against pid reuse.
    pub started_at: u64,
    /// Listening on a non-loopback address: reachable from the local network.
    pub exposed: bool,
    /// Some(reason) when the process must not be killed.
    pub blocked: Option<Blocked>,
    /// Port, executable and folder look like a server run for development.
    pub dev_like: bool,
}

impl Server {
    /// A killable, server-like process running from a project folder: what
    /// the main menu lists. Everything else is "other ports".
    pub fn is_dev_server(&self) -> bool {
        self.dev_like && self.blocked.is_none()
    }

    /// Project name if known, else the process name.
    pub fn display_name(&self) -> &str {
        self.project.as_ref().map_or(&self.process_name, |project| &project.name)
    }

    pub fn url(&self) -> String {
        format!("http://localhost:{}", self.port)
    }
}

struct Owner {
    pid: i32,
    started_at: u64,
    exposed: bool,
}

/// Scans every readable process. Without root that means the current user's
/// processes, which is where dev servers live. Sorted by port.
pub fn scan() -> Vec<Server> {
    let viewer = Viewer { pid: sys::current_pid(), uid: sys::current_uid() };
    let home = std::env::home_dir();

    // One owner per port: forked workers share the socket, keep the oldest
    // process (the parent) so that stopping it stops the whole server.
    let mut owners: BTreeMap<u16, Owner> = BTreeMap::new();
    for pid in sys::list_pids() {
        let sockets = sys::listen_sockets(pid);
        if sockets.is_empty() {
            continue;
        }
        let Some(started_at) = sys::bsd_info(pid).map(|info| info.started_at) else {
            continue;
        };
        for socket in sockets {
            let exposed = !socket.loopback;
            owners
                .entry(socket.port)
                .and_modify(|owner| {
                    owner.exposed |= exposed;
                    if (started_at, pid) < (owner.started_at, owner.pid) {
                        owner.pid = pid;
                        owner.started_at = started_at;
                    }
                })
                .or_insert(Owner { pid, started_at, exposed });
        }
    }

    owners
        .into_iter()
        .filter_map(|(port, owner)| describe(port, &owner, &viewer, home.as_deref()))
        .collect()
}

fn describe(port: u16, owner: &Owner, viewer: &Viewer, home: Option<&std::path::Path>) -> Option<Server> {
    let pid = owner.pid;
    let info = sys::bsd_info(pid)?;
    let exe = sys::exe_path(pid);
    let cwd = sys::cwd(pid);
    let blocked = guard::check(&Subject { pid, uid: info.uid, exe: exe.as_deref() }, viewer);
    let project = cwd.as_deref().and_then(|dir| project::detect(dir, home));
    let dev_like = classify::looks_like_dev_server(port, exe.as_deref(), home)
        && project.as_ref().is_some_and(|project| classify::is_user_project(project, home));
    Some(Server {
        port,
        pid,
        process_name: info.name,
        project,
        cwd,
        memory_bytes: sys::memory_footprint(pid),
        started_at: info.started_at,
        exposed: owner.exposed,
        blocked,
        dev_like,
        exe,
    })
}
