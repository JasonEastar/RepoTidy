//! Pure text for menu rows: no AppKit, so it is unit-testable.

use std::path::Path;

use repotidy_core::{Server, format};

use crate::strings;

/// "~/code/shop" instead of "/Users/me/code/shop".
pub fn short_path(path: &Path) -> String {
    match std::env::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// Second line of a row: "182 MB · 2h 14m · ~/code/shop".
pub fn subtitle(server: &Server) -> String {
    let mut parts = Vec::with_capacity(4);
    if server.exposed {
        parts.push(strings::EXPOSED.to_owned());
    }
    if let Some(bytes) = server.memory_bytes {
        parts.push(format::bytes(bytes));
    }
    parts.push(format::duration(format::seconds_since(server.started_at)));
    match (&server.project, &server.cwd) {
        (Some(project), _) => parts.push(short_path(&project.root)),
        // No project: the name shown is the process, so the path adds nothing
        // unless it is a real folder.
        (None, Some(cwd)) if cwd.parent().is_some() => parts.push(short_path(cwd)),
        _ => {}
    }
    parts.join(" · ")
}

/// Disabled footer of a row's submenu: "node · PID 4821".
pub fn process_line(server: &Server) -> String {
    format!("{} · PID {}", server.process_name, server.pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use repotidy_core::project::Project;
    use std::path::PathBuf;

    fn server() -> Server {
        Server {
            port: 3000,
            pid: 4821,
            process_name: "node".into(),
            project: None,
            cwd: None,
            exe: None,
            memory_bytes: Some(182_000_000),
            started_at: format::seconds_since(0) - 8_040,
            exposed: false,
            blocked: None,
            dev_like: true,
        }
    }

    #[test]
    fn home_is_abbreviated() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(short_path(&home.join("code/shop")), "~/code/shop");
        assert_eq!(short_path(&home), "~");
        assert_eq!(short_path(Path::new("/opt/srv")), "/opt/srv");
    }

    #[test]
    fn subtitle_lists_memory_uptime_and_project_root() {
        let mut s = server();
        s.project = Some(Project { name: "shop".into(), root: PathBuf::from("/opt/shop"), marked: true });
        s.cwd = Some(PathBuf::from("/opt/shop/apps/web"));
        assert_eq!(subtitle(&s), "182 MB · 2h 14m · /opt/shop");
    }

    #[test]
    fn subtitle_flags_exposed_servers_first() {
        let mut s = server();
        s.exposed = true;
        assert_eq!(subtitle(&s), format!("{} · 182 MB · 2h 14m", strings::EXPOSED));
    }

    #[test]
    fn subtitle_skips_unknown_memory_and_root_cwd() {
        let mut s = server();
        s.memory_bytes = None;
        s.cwd = Some(PathBuf::from("/"));
        assert_eq!(subtitle(&s), "2h 14m");
    }

    #[test]
    fn process_line_names_process_and_pid() {
        assert_eq!(process_line(&server()), "node · PID 4821");
    }
}
