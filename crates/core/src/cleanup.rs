//! Finds dependency and build folders that can be deleted and regenerated.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::{git_index, sys};

/// How deep below a scan root projects are looked for.
const MAX_DEPTH: usize = 12;

/// A folder is an artifact only when its parent also holds one of `markers`:
/// a stray directory that happens to be called `target` is never touched.
struct Rule {
    dir: &'static str,
    markers: &'static [&'static str],
}

const NODE: &[&str] = &["package.json"];
const PYTHON: &[&str] = &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"];

const RULES: &[Rule] = &[
    Rule { dir: "node_modules", markers: NODE },
    Rule { dir: ".next", markers: NODE },
    Rule { dir: ".nuxt", markers: NODE },
    Rule { dir: ".turbo", markers: NODE },
    Rule { dir: "target", markers: &["Cargo.toml"] },
    Rule { dir: ".venv", markers: PYTHON },
    Rule { dir: "venv", markers: PYTHON },
    // The lock file is what makes `pod install` reproduce the folder.
    Rule { dir: "Pods", markers: &["Podfile.lock"] },
];

/// A regenerable folder inside a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    /// The folder to delete, e.g. `~/code/shop/node_modules`.
    pub path: PathBuf,
    /// The folder holding it, e.g. `~/code/shop`.
    pub project_root: PathBuf,
    /// Seconds since a file of the project, or of the repository around it,
    /// last changed. Artifacts do not count. None when unknown.
    pub idle_secs: Option<u64>,
}

impl Artifact {
    pub fn dir_name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn project_name(&self) -> String {
        crate::project::friendly_name(&self.project_root)
    }
}

/// Folders that hold media, apps, system or tool data rather than projects.
const NOT_PROJECT_FOLDERS: &[&str] =
    &["Library", "Applications", "Movies", "Music", "Pictures", "Public", "System", "Users", "Backups.backupdb"];

/// Where projects are looked for when nobody says otherwise: the folders of
/// `home` and of every external disk. Nothing depends on how a particular
/// Mac is organised. Can block on a slow disk: call it off the main thread.
pub fn default_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = project_folders(home, home);
    for volume in sys::browsable_volumes() {
        match std::fs::read_dir(&volume) {
            // Kept as is, so that the scan can report it as unreadable.
            Err(error) if error.kind() == ErrorKind::PermissionDenied => roots.push(volume),
            // Time Machine disks hold copies of projects, not projects.
            _ if volume.join("backup_manifest.plist").exists() || volume.join("Backups.backupdb").exists() => {}
            _ => roots.extend(project_folders(&volume, home)),
        }
    }
    roots
}

/// Visible folders directly in `parent`, minus the reserved ones.
fn project_folders(parent: &Path, home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(parent) else { return Vec::new() };
    let mut roots: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && !NOT_PROJECT_FOLDERS.contains(&name.as_str())
        })
        .map(|entry| entry.path())
        .filter(|root| is_valid_root(root, Some(home)))
        .collect();
    roots.sort();
    roots
}

/// Whether `root` may be scanned. Refused: `/`, the home folder itself (too
/// broad: it reaches `~/Library` and cloud folders), system and app
/// locations, and anything inside an artifact folder or an app bundle, where
/// "dependency folders" belong to an install rather than to a project.
pub fn is_valid_root(root: &Path, home: Option<&Path>) -> bool {
    const SYSTEM: &[&str] = &["/System", "/Library", "/Applications", "/usr", "/opt", "/bin", "/sbin", "/private"];
    if !root.is_absolute() || root.parent().is_none() || Some(root) == home {
        return false;
    }
    let in_system = SYSTEM.iter().any(|system| root.starts_with(system));
    // `/Volumes/work` is a whole disk; `/Volumes/work/code` is a fine place for projects.
    let whole_volume = root.starts_with("/Volumes") && root.components().count() <= 3;
    let in_user_library = home.is_some_and(|home| root.starts_with(home.join("Library")));
    let inside_special = root.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        RULES.iter().any(|rule| rule.dir == name) || name.ends_with(".app") || name.ends_with(".framework")
    });
    !in_system && !whole_volume && !in_user_library && !inside_special
}

/// Whether `path` is, right now, a folder its project can recreate: a real
/// directory with a known name, next to its marker file, and not committed to
/// git (some teams commit `Pods` or vendored dependencies on purpose).
pub fn is_regenerable(path: &Path) -> bool {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return false };
    let known = RULES.iter().any(|rule| name == rule.dir && rule.markers.iter().any(|marker| parent.join(marker).is_file()));
    known && path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) && !git_index::has_tracked_files(path)
}

/// Walks `root` and reports every artifact through `on_found`. Sizes are left
/// to the caller: finding is quick, measuring is not.
/// Hidden folders and symlinks are not entered; artifacts are not searched
/// for nested artifacts. Stops as soon as `cancel` is set.
pub fn find(root: &Path, cancel: &AtomicBool, on_found: &mut dyn FnMut(Artifact)) {
    walk(root, 0, &mut Search { root, cancel, on_found, activity: HashMap::new() });
}

struct Search<'a> {
    root: &'a Path,
    cancel: &'a AtomicBool,
    on_found: &'a mut dyn FnMut(Artifact),
    /// Newest change per activity root: monorepos ask for the same one often.
    activity: HashMap<PathBuf, Option<SystemTime>>,
}

impl Search<'_> {
    fn idle_secs(&mut self, project_root: &Path) -> Option<u64> {
        let root = activity_root(project_root, self.root);
        let newest = *self.activity.entry(root.to_path_buf()).or_insert_with(|| newest_change(root, 0, self.cancel));
        Some(SystemTime::now().duration_since(newest?).map_or(0, |age| age.as_secs()))
    }
}

fn walk(dir: &Path, depth: usize, search: &mut Search) {
    if depth > MAX_DEPTH || search.cancel.load(Ordering::Relaxed) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        // file_type does not follow symlinks: linked folders are skipped.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            subdirs.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    for name in subdirs {
        let path = dir.join(&name);
        if let Some(rule) = RULES.iter().find(|rule| rule.dir == name) {
            if rule.markers.iter().any(|marker| dir.join(marker).is_file()) {
                let idle_secs = search.idle_secs(dir);
                (search.on_found)(Artifact { path, project_root: dir.to_path_buf(), idle_secs });
            }
            // Matched name without marker: not ours, and not worth entering.
            continue;
        }
        // Installed apps ship their own dependency folders: never ours to clean.
        let is_bundle = [".app", ".framework", ".bundle", ".plugin"].iter().any(|suffix| name.ends_with(suffix));
        if !name.starts_with('.') && !is_bundle {
            walk(&path, depth + 1, search);
        }
    }
}

/// Folder whose files tell whether somebody still works on the project: the
/// git repository around it, else the project itself. An `ios` folder counts
/// as part of the app that holds it. Never looks above `scan_root`.
fn activity_root<'a>(project_root: &'a Path, scan_root: &Path) -> &'a Path {
    let inside = || project_root.ancestors().take_while(|dir| dir.starts_with(scan_root));
    let holds_app = |dir: &&Path| ["package.json", "pubspec.yaml"].iter().any(|marker| dir.join(marker).is_file());
    inside().find(|dir| dir.join(".git").exists()).or_else(|| inside().take(2).filter(holds_app).last()).unwrap_or(project_root)
}

/// Newest modification time of any file under `dir`. Artifacts, hidden folders
/// and Finder's `.DS_Store` are ignored: installs, builds and browsing are not
/// "working on it".
fn newest_change(dir: &Path, depth: usize, cancel: &AtomicBool) -> Option<SystemTime> {
    if depth > MAX_DEPTH || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut newest = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        let changed = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let skipped = name.as_encoded_bytes().starts_with(b".") || RULES.iter().any(|rule| name == rule.dir);
            if skipped { None } else { newest_change(&entry.path(), depth + 1, cancel) }
        } else if name == ".DS_Store" {
            None
        } else {
            entry.metadata().ok().and_then(|meta| meta.modified().ok())
        };
        newest = newest.max(changed);
    }
    newest
}
