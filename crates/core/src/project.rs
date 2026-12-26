//! Derives a human project name from the directory a process runs in.

use std::path::{Path, PathBuf};

/// Files/dirs that mark the root of a project.
const MARKERS: &[&str] = &[
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "go.mod",
    "Gemfile",
    "composer.json",
    "pom.xml",
    "build.gradle",
    "deno.json",
    ".git",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub root: PathBuf,
    /// A marker file was found. False when `root` is just the cwd.
    pub marked: bool,
}

/// Nearest ancestor of `cwd` (inclusive) holding a project marker; falls back
/// to `cwd` itself. None for `/`, the home directory, or anything outside a
/// real folder: those are daemons and GUI apps, not projects.
///
/// The walk never reaches `home` or `/`, so a dotfiles repo in the home
/// directory does not swallow every process started from a terminal.
pub fn detect(cwd: &Path, home: Option<&Path>) -> Option<Project> {
    let is_boundary = |dir: &Path| dir.parent().is_none() || Some(dir) == home;
    // ~/Library holds app containers and tool data, never the user's projects.
    let in_library = home.is_some_and(|home| cwd.starts_with(home.join("Library")));
    if !cwd.is_absolute() || is_boundary(cwd) || in_library {
        return None;
    }
    let marked_root = cwd
        .ancestors()
        .take_while(|dir| !is_boundary(dir))
        .find(|dir| MARKERS.iter().any(|marker| dir.join(marker).exists()));
    let root = marked_root.unwrap_or(cwd);
    root.file_name()?;
    Some(Project { name: friendly_name(root), root: root.to_path_buf(), marked: marked_root.is_some() })
}

/// Folder names that say nothing on their own: the platform or tier of a
/// bigger project.
const GENERIC_NAMES: &[&str] =
    &["ios", "android", "app", "web", "client", "server", "frontend", "backend", "api", "src", "packages"];

/// Name to show for a project folder: its own name, prefixed by the parent's
/// when it is generic ("shop/ios" rather than "ios").
pub fn friendly_name(root: &Path) -> String {
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    let parent = root.parent().and_then(Path::file_name).map(|parent| parent.to_string_lossy());
    match parent {
        Some(parent) if GENERIC_NAMES.contains(&name.to_lowercase().as_str()) => format!("{parent}/{name}"),
        _ => name.into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Real temp directory tree, removed on drop.
    struct TempTree(PathBuf);

    impl TempTree {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("repotidy-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir.canonicalize().unwrap())
        }
        fn dir(&self, rel: &str) -> PathBuf {
            let path = self.0.join(rel);
            fs::create_dir_all(&path).unwrap();
            path
        }
        fn file(&self, rel: &str) {
            let path = self.0.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn marker_in_cwd_names_the_project() {
        let tree = TempTree::new("cwd");
        tree.file("shop/package.json");
        let project = detect(&tree.dir("shop"), None).unwrap();
        assert_eq!(project.name, "shop");
        assert_eq!(project.root, tree.0.join("shop"));
        assert!(project.marked);
    }

    #[test]
    fn walks_up_to_the_nearest_marker() {
        let tree = TempTree::new("up");
        tree.file("billing/Cargo.toml");
        let project = detect(&tree.dir("billing/target/debug"), None).unwrap();
        assert_eq!(project.name, "billing");
    }

    #[test]
    fn nearest_marker_wins_in_a_monorepo() {
        let tree = TempTree::new("mono");
        tree.dir("mono/.git");
        tree.file("mono/apps/storefront/package.json");
        assert_eq!(detect(&tree.dir("mono/apps/storefront/src"), None).unwrap().name, "storefront");
        assert_eq!(detect(&tree.dir("mono/docs"), None).unwrap().name, "mono");
    }

    #[test]
    fn generic_folder_names_are_qualified_by_their_parent() {
        assert_eq!(friendly_name(Path::new("/code/shop/ios")), "shop/ios");
        assert_eq!(friendly_name(Path::new("/code/shop/App")), "shop/App");
        assert_eq!(friendly_name(Path::new("/code/shop")), "shop");
        assert_eq!(friendly_name(Path::new("/ios")), "ios");
        let tree = TempTree::new("generic");
        tree.file("shop/web/package.json");
        assert_eq!(detect(&tree.dir("shop/web"), None).unwrap().name, "shop/web");
    }

    #[test]
    fn without_marker_uses_the_cwd_name() {
        let tree = TempTree::new("plain");
        let project = detect(&tree.dir("scratch/demo"), None).unwrap();
        assert_eq!(project.name, "demo");
        assert!(!project.marked);
    }

    #[test]
    fn home_and_root_are_not_projects() {
        let tree = TempTree::new("home");
        let home = tree.dir("home");
        tree.dir("home/.git"); // dotfiles repo
        assert_eq!(detect(&home, Some(&home)), None);
        assert_eq!(detect(Path::new("/"), Some(&home)), None);
        assert_eq!(detect(Path::new("relative/dir"), None), None);
    }

    #[test]
    fn app_containers_under_library_are_not_projects() {
        let tree = TempTree::new("library");
        let home = tree.dir("home");
        tree.file("home/Library/Containers/com.docker.docker/Data/package.json");
        assert_eq!(detect(&tree.dir("home/Library/Containers/com.docker.docker/Data"), Some(&home)), None);
        assert!(detect(&tree.dir("home/code/Library"), Some(&home)).is_some(), "only the top-level Library");
    }

    #[test]
    fn home_marker_does_not_capture_subfolders() {
        let tree = TempTree::new("dotfiles");
        let home = tree.dir("home");
        tree.dir("home/.git");
        let project = detect(&tree.dir("home/code/blog"), Some(&home)).unwrap();
        assert_eq!(project.name, "blog");
    }
}
