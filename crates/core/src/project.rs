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
    if !cwd.is_absolute() || is_boundary(cwd) {
        return None;
    }
    let marked_root = cwd
        .ancestors()
        .take_while(|dir| !is_boundary(dir))
        .find(|dir| MARKERS.iter().any(|marker| dir.join(marker).exists()));
    let root = marked_root.unwrap_or(cwd);
    let name = root.file_name()?.to_string_lossy().into_owned();
    Some(Project { name, root: root.to_path_buf(), marked: marked_root.is_some() })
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
        tree.file("api/Cargo.toml");
        let project = detect(&tree.dir("api/target/debug"), None).unwrap();
        assert_eq!(project.name, "api");
    }

    #[test]
    fn nearest_marker_wins_in_a_monorepo() {
        let tree = TempTree::new("mono");
        tree.dir("mono/.git");
        tree.file("mono/apps/web/package.json");
        assert_eq!(detect(&tree.dir("mono/apps/web/src"), None).unwrap().name, "web");
        assert_eq!(detect(&tree.dir("mono/docs"), None).unwrap().name, "mono");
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
    fn home_marker_does_not_capture_subfolders() {
        let tree = TempTree::new("dotfiles");
        let home = tree.dir("home");
        tree.dir("home/.git");
        let project = detect(&tree.dir("home/code/blog"), Some(&home)).unwrap();
        assert_eq!(project.name, "blog");
    }
}
