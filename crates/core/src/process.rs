//! Process identity and the "what is eating my RAM" list.

use std::path::PathBuf;

use crate::classify;
use crate::guard::{self, Subject, Viewer};
use crate::project::{self, Project};
use crate::sys;

/// Identifies one process instance. The start time tells a process apart
/// from a later one that reuses its pid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessRef {
    pub pid: i32,
    /// Seconds since the Unix epoch.
    pub started_at: u64,
}

/// A killable background process using a lot of memory.
#[derive(Debug, Clone)]
pub struct HeavyProcess {
    pub process: ProcessRef,
    pub name: String,
    pub memory_bytes: u64,
    pub project: Option<Project>,
    pub exe: Option<PathBuf>,
}

/// The user's own, killable background processes with a physical footprint
/// of at least `min_bytes`, biggest first, at most `limit`.
///
/// GUI apps and their helpers are left out on purpose: they have a window to
/// quit them from. What gets forgotten is what runs without one: emulators,
/// build daemons, CLI sessions, servers.
pub fn heavy_processes(min_bytes: u64, limit: usize) -> Vec<HeavyProcess> {
    let viewer = Viewer { pid: sys::current_pid(), uid: sys::current_uid() };
    let home = std::env::home_dir();

    // Memory first: it is one cheap call and rules out almost every pid.
    let mut big: Vec<(i32, u64)> = sys::list_pids()
        .into_iter()
        .filter_map(|pid| sys::memory_footprint(pid).map(|bytes| (pid, bytes)))
        .filter(|&(_, bytes)| bytes >= min_bytes)
        .collect();
    big.sort_by_key(|&(_, bytes)| std::cmp::Reverse(bytes));

    big.into_iter()
        .filter_map(|(pid, memory_bytes)| {
            let info = sys::bsd_info(pid)?;
            let exe = sys::exe_path(pid);
            if guard::check(&Subject { pid, uid: info.uid, exe: exe.as_deref() }, &viewer).is_some() {
                return None;
            }
            if exe.as_deref().is_some_and(classify::is_gui_app_binary) {
                return None;
            }
            let project = sys::cwd(pid).and_then(|cwd| project::detect(&cwd, home.as_deref()));
            Some(HeavyProcess {
                process: ProcessRef { pid, started_at: info.started_at },
                name: full_name(info.name, exe.as_deref()),
                memory_bytes,
                project,
                exe,
            })
        })
        .take(limit)
        .collect()
}

/// The kernel keeps at most 31 bytes of a process name; when it was cut, the
/// executable's file name is the full one.
fn full_name(name: String, exe: Option<&std::path::Path>) -> String {
    const KERNEL_NAME_LIMIT: usize = 31;
    match exe.and_then(|exe| exe.file_name()) {
        Some(file_name) if name.len() >= KERNEL_NAME_LIMIT => file_name.to_string_lossy().into_owned(),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn truncated_names_are_completed_from_the_executable() {
        let exe = Path::new("/opt/tools/a-very-long-background-worker-process-name");
        assert_eq!(full_name("a-very-long-background-worker-p".into(), Some(exe)), "a-very-long-background-worker-process-name");
        assert_eq!(full_name("node".into(), Some(Path::new("/opt/homebrew/bin/node"))), "node");
        assert_eq!(full_name("a-very-long-background-worker-p".into(), None), "a-very-long-background-worker-p");
    }

    #[test]
    fn never_lists_the_own_guarded_process() {
        let me = std::process::id() as i32;
        // Own process is guarded (never killable), so it must not be listed.
        assert!(heavy_processes(0, usize::MAX).iter().all(|process| process.process.pid != me));
    }

    #[test]
    fn result_is_sorted_biggest_first_and_limited() {
        let heavy = heavy_processes(1, 5);
        assert!(heavy.len() <= 5);
        assert!(heavy.windows(2).all(|pair| pair[0].memory_bytes >= pair[1].memory_bytes));
        assert!(heavy.iter().all(|process| !process.exe.as_deref().is_some_and(classify::is_gui_app_binary)));
    }
}
