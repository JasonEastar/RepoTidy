//! Pure text for menu rows: no AppKit, so it is unit-testable.

use std::path::Path;

use repotidy_core::{HeavyProcess, Server, format};

use crate::cleanup_state::{Category, CleanItem, ItemKind};
use crate::strings;

/// A dev server running this long has probably been forgotten.
pub const STALE_SERVER_SECS: u64 = 3 * 86_400;

/// "~/code/shop" instead of "/Users/me/code/shop".
pub fn short_path(path: &Path) -> String {
    match std::env::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

pub fn uptime_secs(server: &Server) -> u64 {
    format::seconds_since(server.started_at)
}

/// Second line of a server row: "182 MB · 2h 14m · ~/code/shop".
pub fn subtitle(server: &Server) -> String {
    let mut parts = Vec::with_capacity(4);
    if server.exposed {
        parts.push(strings::EXPOSED.to_owned());
    }
    if let Some(container) = &server.container {
        parts.push(format!("Docker · {}", container.image));
        return parts.join(" · ");
    }
    if let Some(bytes) = server.memory_bytes {
        parts.push(format::bytes(bytes));
    }
    parts.push(format::duration(uptime_secs(server)));
    match (&server.project, &server.cwd) {
        (Some(project), _) => parts.push(short_path(&project.root)),
        // No project: the name shown is the process, so the path adds nothing
        // unless it is a real folder.
        (None, Some(cwd)) if cwd.parent().is_some() => parts.push(short_path(cwd)),
        _ => {}
    }
    parts.join(" · ")
}

/// Disabled footer of a submenu: "node · PID 4821".
pub fn process_line(name: &str, pid: i32) -> String {
    format!("{name} · PID {pid}")
}

/// Second line of a memory row: "shop · 2d 3h".
pub fn heavy_subtitle(process: &HeavyProcess) -> String {
    let uptime = format::duration(format::seconds_since(process.process.started_at));
    match &process.project {
        Some(project) => format!("{} · {uptime}", project.name),
        None => uptime,
    }
}

/// "3 tháng không đụng" for a project folder untouched for `secs`.
pub fn idle(secs: u64) -> String {
    match secs / 86_400 {
        0 => "sửa hôm nay".to_owned(),
        days @ 1..60 => format!("{days} ngày không đụng"),
        days @ 60..730 => format!("{} tháng không đụng", days / 30),
        days => format!("{} năm không đụng", days / 365),
    }
}

/// Name shown for a cleanup row: "shop", "api / target" or "npm cache".
/// `node_modules` is left out because it has a tab of its own.
pub fn clean_name(item: &CleanItem) -> String {
    match &item.kind {
        ItemKind::Artifact { project_root, .. } => {
            let project = repotidy_core::project::friendly_name(project_root);
            match item.category() {
                Category::NodeModules => project,
                _ => format!("{project} / {}", item.path.file_name().unwrap_or_default().to_string_lossy()),
            }
        }
        ItemKind::Cache { label } => (*label).to_owned(),
    }
}

/// Second line of a cleanup row: "3 tháng không đụng · ~/code/shop".
pub fn clean_subtitle(item: &CleanItem) -> String {
    match &item.kind {
        ItemKind::Artifact { project_root, idle_secs } => match idle_secs {
            Some(secs) => format!("{} · {}", idle(*secs), short_path(project_root)),
            None => short_path(project_root),
        },
        ItemKind::Cache { .. } => short_path(&item.path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use repotidy_core::docker::Container;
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
            container: None,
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
    fn container_subtitle_shows_the_image_not_the_runtime_process() {
        let mut s = server();
        s.exposed = true;
        s.container = Some(Container { id: "ab12".into(), name: "shop-db".into(), image: "postgres:16".into() });
        assert_eq!(subtitle(&s), format!("{} · Docker · postgres:16", strings::EXPOSED));
    }

    #[test]
    fn idle_picks_a_natural_unit() {
        assert_eq!(idle(3_600), "sửa hôm nay");
        assert_eq!(idle(5 * 86_400), "5 ngày không đụng");
        assert_eq!(idle(95 * 86_400), "3 tháng không đụng");
        assert_eq!(idle(800 * 86_400), "2 năm không đụng");
    }

    #[test]
    fn cleanup_rows_name_project_and_folder() {
        let artifact = CleanItem {
            id: 1,
            path: PathBuf::from("/opt/shop/node_modules"),
            bytes: 1,
            kind: ItemKind::Artifact { project_root: PathBuf::from("/opt/shop"), idle_secs: Some(95 * 86_400) },
        };
        assert_eq!(clean_name(&artifact), "shop");
        let build = CleanItem { path: PathBuf::from("/opt/shop/.next"), ..artifact.clone() };
        assert_eq!(clean_name(&build), "shop / .next");
        assert_eq!(clean_subtitle(&artifact), "3 tháng không đụng · /opt/shop");

        let cache = CleanItem { id: 2, path: PathBuf::from("/opt/cache"), bytes: 1, kind: ItemKind::Cache { label: "npm cache" } };
        assert_eq!(clean_name(&cache), "npm cache");
        assert_eq!(clean_subtitle(&cache), "/opt/cache");
    }

    #[test]
    fn process_line_names_process_and_pid() {
        assert_eq!(process_line("node", 4821), "node · PID 4821");
    }
}
