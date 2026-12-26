//! Disk cleanup results, the user's selection, and the background scan.
//!
//! No AppKit here: the scan runs on worker threads and hands items over a
//! channel that the cleanup window drains from a short-lived timer.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use repotidy_core::{cleanup, disk};

/// Smaller finds are not worth a row.
const MIN_BYTES: u64 = 1_000_000;
/// Results older than this are refreshed when the window opens again.
const MAX_AGE: Duration = Duration::from_secs(600);
/// A project untouched for this long is offered by "select old projects".
pub const STALE_DAYS: u64 = 30;
const STALE_SECS: u64 = STALE_DAYS * 86_400;
/// Threads measuring folders. Mostly waiting on the disk, so a few suffice.
const SIZERS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    /// Dependency or build folder inside a project.
    Artifact { project_root: PathBuf, idle_secs: Option<u64> },
    /// Shared cache of a developer tool.
    Cache { label: &'static str },
}

/// The tabs of the cleanup window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Category {
    #[default]
    NodeModules,
    Build,
    Cache,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::NodeModules, Category::Build, Category::Cache];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanItem {
    /// Never reused within a run. Rows refer to items by id, not by position:
    /// the list re-sorts while a scan is filling it.
    pub id: u64,
    pub path: PathBuf,
    pub bytes: u64,
    pub kind: ItemKind,
}

impl CleanItem {
    pub fn category(&self) -> Category {
        match &self.kind {
            ItemKind::Cache { .. } => Category::Cache,
            ItemKind::Artifact { .. } if self.path.ends_with("node_modules") => Category::NodeModules,
            ItemKind::Artifact { .. } => Category::Build,
        }
    }

    /// True when a server runs from the item's project, or from a monorepo
    /// around it: deleting dependencies under a live process breaks it in
    /// confusing ways.
    pub fn is_locked(&self, running: &Running) -> bool {
        match &self.kind {
            ItemKind::Artifact { project_root, .. } => {
                running.folders.iter().any(|folder| folder.starts_with(project_root))
                    || running.projects.iter().any(|project| project_root.starts_with(project))
            }
            ItemKind::Cache { .. } => false,
        }
    }

    /// Whether nobody has worked on the item's project for a long time.
    pub fn is_stale(&self) -> bool {
        matches!(self.kind, ItemKind::Artifact { idle_secs: Some(secs), .. } if secs >= STALE_SECS)
    }

    /// Checked right before deleting: the scan may be long out of date.
    pub fn is_still_deletable(&self) -> bool {
        match self.kind {
            ItemKind::Artifact { .. } => cleanup::is_regenerable(&self.path),
            ItemKind::Cache { .. } => self.path.symlink_metadata().is_ok_and(|meta| meta.is_dir()),
        }
    }
}

/// Where processes that listen on a port run from.
#[derive(Debug, Default)]
pub struct Running {
    pub folders: Vec<PathBuf>,
    /// Roots of the projects those folders belong to, where one was recognised.
    pub projects: Vec<PathBuf>,
}

enum Event {
    Found(CleanItem),
    /// macOS privacy settings keep us out of this folder.
    Denied(PathBuf),
}

#[derive(Default)]
pub struct CleanupState {
    /// Biggest first.
    items: Vec<CleanItem>,
    selected: HashSet<u64>,
    denied: Vec<PathBuf>,
    incoming: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    finished_at: Option<Instant>,
    next_id: u64,
}

impl CleanupState {
    pub fn item(&self, id: u64) -> Option<&CleanItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn in_category(&self, category: Category) -> impl Iterator<Item = &CleanItem> {
        self.items.iter().filter(move |item| item.category() == category)
    }

    pub fn is_scanning(&self) -> bool {
        self.incoming.is_some()
    }

    pub fn needs_scan(&self) -> bool {
        !self.is_scanning() && self.finished_at.is_none_or(|at| at.elapsed() > MAX_AGE)
    }

    pub fn total_bytes(&self) -> u64 {
        self.items.iter().map(|item| item.bytes).sum()
    }

    /// Folders macOS refused to let us read during the last scan.
    pub fn denied(&self) -> &[PathBuf] {
        &self.denied
    }

    pub fn is_selected(&self, id: u64) -> bool {
        self.selected.contains(&id)
    }

    pub fn set_selected(&mut self, id: u64, selected: bool) {
        if selected {
            self.selected.insert(id);
        } else {
            self.selected.remove(&id);
        }
    }

    /// Makes the stale, unlocked items of one tab its whole selection.
    pub fn select_stale(&mut self, category: Category, running: &Running) {
        for item in self.items.iter().filter(|item| item.category() == category) {
            if item.is_stale() && !item.is_locked(running) {
                self.selected.insert(item.id);
            } else {
                self.selected.remove(&item.id);
            }
        }
    }

    /// Selected, still unlocked items of one tab. Never reaches into other
    /// tabs: what gets deleted is what the user is looking at.
    pub fn selection(&self, category: Category, running: &Running) -> Vec<CleanItem> {
        self.in_category(category)
            .filter(|item| self.selected.contains(&item.id) && !item.is_locked(running))
            .cloned()
            .collect()
    }

    /// Drops current results and scans `roots` (every project folder of the
    /// machine when None) plus the tool caches under `home` in the background. A scan already in flight is cancelled.
    pub fn start(&mut self, roots: Option<Vec<PathBuf>>, home: Option<PathBuf>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.items.clear();
        self.selected.clear();
        self.denied.clear();
        self.finished_at = None;

        let (events, incoming) = channel();
        self.incoming = Some(incoming);
        let cancel = Arc::clone(&self.cancel);
        std::thread::spawn(move || {
            let roots = roots.unwrap_or_else(|| home.as_deref().map(cleanup::default_roots).unwrap_or_default());
            let (jobs, queue) = channel::<CleanItem>();
            let queue = Mutex::new(queue);
            // Send errors mean the receiver was replaced by a newer scan.
            std::thread::scope(|scope| {
                for _ in 0..SIZERS {
                    let events = events.clone();
                    let (queue, cancel) = (&queue, &cancel);
                    scope.spawn(move || {
                        loop {
                            // The lock is released before the slow measuring.
                            let Ok(job) = queue.lock().unwrap().recv() else { break };
                            if !job.is_still_deletable() {
                                continue; // For example committed to git.
                            }
                            let bytes = disk::dir_size(&job.path, cancel);
                            let _ = events.send(Event::Found(CleanItem { bytes, ..job }));
                        }
                    });
                }
                for root in &roots {
                    if std::fs::read_dir(root).is_err_and(|error| error.kind() == ErrorKind::PermissionDenied) {
                        let _ = events.send(Event::Denied(root.clone()));
                        continue;
                    }
                    cleanup::find(root, &cancel, &mut |artifact| {
                        let kind = ItemKind::Artifact { project_root: artifact.project_root, idle_secs: artifact.idle_secs };
                        let _ = jobs.send(CleanItem { id: 0, path: artifact.path, bytes: 0, kind });
                    });
                }
                for cache in home.iter().flat_map(|home| disk::tool_caches(home)) {
                    let _ = jobs.send(CleanItem { id: 0, path: cache.path, bytes: 0, kind: ItemKind::Cache { label: cache.label } });
                }
                drop(jobs); // Lets the sizers finish once the queue is empty.
            });
        });
    }

    /// Moves finished work from the scan into `items`. True when anything
    /// visible changed (new items, or the scan just ended).
    pub fn poll(&mut self) -> bool {
        let Some(incoming) = &self.incoming else { return false };
        let mut changed = false;
        loop {
            match incoming.try_recv() {
                Ok(Event::Found(item)) => {
                    // Overlapping roots report the same folder twice.
                    // A folder trashed while it was being measured is gone.
                    if item.bytes >= MIN_BYTES && item.path.exists() && !self.items.iter().any(|known| known.path == item.path) {
                        self.next_id += 1;
                        self.items.push(CleanItem { id: self.next_id, ..item });
                        changed = true;
                    }
                }
                Ok(Event::Denied(folder)) => {
                    self.denied.push(folder);
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.incoming = None;
                    self.finished_at = Some(Instant::now());
                    changed = true;
                    break;
                }
            }
        }
        if changed {
            self.items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        }
        changed
    }

    /// Forgets an item after it was deleted.
    pub fn remove(&mut self, path: &Path) {
        self.items.retain(|item| item.path != path);
    }

    /// Polls until the running scan ends. For the command-line diagnostics.
    pub fn wait(&mut self) {
        while self.is_scanning() {
            self.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn tree(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("repotidy-state-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn write(path: PathBuf, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![1u8; bytes]).unwrap();
    }

    fn paths(state: &CleanupState, category: Category) -> Vec<PathBuf> {
        state.in_category(category).map(|item| item.path.clone()).collect()
    }

    #[test]
    fn scans_into_tabs_sorted_by_size_and_skips_tiny_folders() {
        let root = tree("scan");
        let home = tree("scan-home");
        write(root.join("big/package.json"), 2);
        write(root.join("big/node_modules/blob"), 6_000_000);
        write(root.join("medium/package.json"), 2);
        write(root.join("medium/node_modules/blob"), 3_000_000);
        write(root.join("tiny/package.json"), 2);
        write(root.join("tiny/node_modules/blob"), 1_000);
        write(root.join("api/Cargo.toml"), 2);
        write(root.join("api/target/blob"), 4_000_000);
        write(home.join(".npm/_cacache/blob"), 5_000_000);

        let mut state = CleanupState::default();
        assert!(state.needs_scan());
        state.start(Some(vec![root.clone(), root.clone()]), Some(home.clone()));
        assert!(state.is_scanning() && !state.needs_scan());
        state.wait();

        assert_eq!(paths(&state, Category::NodeModules), [root.join("big/node_modules"), root.join("medium/node_modules")]);
        assert_eq!(paths(&state, Category::Build), [root.join("api/target")]);
        assert_eq!(paths(&state, Category::Cache), [home.join(".npm/_cacache")]);
        assert!(state.total_bytes() >= 18_000_000);
        assert!(state.denied().is_empty());
        assert!(!state.needs_scan(), "fresh results are reused");

        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn selection_is_per_tab_skips_locked_items_and_survives_removals() {
        let root = tree("select");
        for project in ["a", "b", "c"] {
            write(root.join(project).join("package.json"), 2);
            write(root.join(project).join("node_modules/blob"), 2_000_000);
        }
        write(root.join("d/Cargo.toml"), 2);
        write(root.join("d/target/blob"), 2_000_000);
        let mut state = CleanupState::default();
        state.start(Some(vec![root.clone()]), None);
        state.wait();

        let ids: Vec<u64> = state.items.iter().map(|item| item.id).collect();
        ids.iter().for_each(|&id| state.set_selected(id, true));
        let selected = |state: &CleanupState, running: &Running| -> Vec<PathBuf> {
            state.selection(Category::NodeModules, running).into_iter().map(|item| item.path).collect()
        };
        assert_eq!(selected(&state, &Running::default()).len(), 3, "the Rust target belongs to another tab");
        assert_eq!(selected(&state, &Running { folders: vec![root.join("b/src")], projects: vec![root.join("b")] }), [root.join("a/node_modules"), root.join("c/node_modules")]);

        let gone = state.in_category(Category::NodeModules).next().unwrap().clone();
        state.remove(&gone.path);
        assert_eq!(state.item(gone.id), None, "a removed id never resolves to a neighbour");
        assert_eq!(selected(&state, &Running::default()).len(), 2);

        state.start(Some(vec![root.clone()]), None);
        state.wait();
        assert!(selected(&state, &Running::default()).is_empty(), "a new scan starts with nothing selected");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn select_stale_picks_only_old_unlocked_projects_of_the_tab() {
        let root = tree("stale");
        for (project, days) in [("ancient", 400), ("served", 400), ("month", 31), ("recent", 29)] {
            write(root.join(project).join("node_modules/blob"), 2_000_000);
            write(root.join(project).join("package.json"), 2);
            let edited = std::time::SystemTime::now() - Duration::from_secs(days * 86_400);
            fs::File::open(root.join(project).join("package.json")).unwrap().set_modified(edited).unwrap();
        }
        write(root.join("rust/target/blob"), 2_000_000);
        write(root.join("rust/Cargo.toml"), 2);
        let mut state = CleanupState::default();
        state.start(Some(vec![root.clone()]), None);
        state.wait();

        let running = Running { folders: vec![root.join("served")], projects: vec![] };
        let recent = state.in_category(Category::NodeModules).find(|item| item.path.starts_with(root.join("recent"))).unwrap().id;
        let build = state.in_category(Category::Build).next().unwrap().id;
        state.set_selected(recent, true);
        state.set_selected(build, true);
        state.select_stale(Category::NodeModules, &running);
        // Even if the server stops later, its project was not picked.
        let picked: Vec<_> = state.selection(Category::NodeModules, &Running::default()).into_iter().map(|item| item.path).collect();
        assert_eq!(picked, [root.join("ancient/node_modules"), root.join("month/node_modules")]);
        assert!(state.is_selected(build), "other tabs keep their selection");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unreadable_roots_are_reported_not_silently_skipped() {
        let root = tree("denied");
        fs::set_permissions(&root, fs::Permissions::from_mode(0o000)).unwrap();
        let mut state = CleanupState::default();
        state.start(Some(vec![root.clone()]), None);
        state.wait();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(state.denied(), [root]);
    }

    #[test]
    fn restarting_discards_the_previous_scan() {
        let first = tree("restart-a");
        let second = tree("restart-b");
        for (root, project) in [(&first, "a"), (&second, "b")] {
            write(root.join(project).join("package.json"), 2);
            write(root.join(project).join("node_modules/blob"), 2_000_000);
        }
        let mut state = CleanupState::default();
        state.start(Some(vec![first.clone()]), None);
        state.start(Some(vec![second.clone()]), None);
        state.wait();
        assert_eq!(paths(&state, Category::NodeModules), [second.join("b/node_modules")]);
        fs::remove_dir_all(first).unwrap();
        fs::remove_dir_all(second).unwrap();
    }

    #[test]
    fn artifacts_are_locked_while_a_server_runs_inside_the_project() {
        let artifact = |root: &str| CleanItem {
            id: 1,
            path: PathBuf::from(root).join("node_modules"),
            bytes: 1,
            kind: ItemKind::Artifact { project_root: root.into(), idle_secs: None },
        };
        let running = Running { folders: vec!["/code/shop/apps/web".into()], projects: vec!["/code/shop/apps/web".into()] };
        assert!(artifact("/code/shop/apps/web").is_locked(&running));
        assert!(artifact("/code/shop").is_locked(&running), "monorepo root above the running app");
        assert!(!artifact("/code/shop/apps/admin").is_locked(&running));
        assert!(!artifact("/code/shop-old").is_locked(&running), "name prefix is not a parent folder");
        let monorepo = Running { folders: vec!["/code/shop".into()], projects: vec!["/code/shop".into()] };
        assert!(artifact("/code/shop/apps/web").is_locked(&monorepo), "started from the root, uses the app's folder");
        let unrelated = Running { folders: vec!["/code".into()], projects: vec![] };
        assert!(!artifact("/code/shop").is_locked(&unrelated), "a plain parent folder is not a project");
        let cache = CleanItem { id: 2, path: "/code/shop".into(), bytes: 1, kind: ItemKind::Cache { label: "npm cache" } };
        assert!(!cache.is_locked(&running));
    }

    /// Mounts a scratch disk, so it is slow and runs only on request:
    /// `cargo test -p repotidy -- --ignored`. Everything, including the
    /// trashed folder, disappears with the disk image.
    #[test]
    #[ignore = "mounts a disk image"]
    fn finds_and_trashes_projects_of_another_home_and_an_external_disk() {
        let run = |program: &str, args: &[&str]| {
            let output = std::process::Command::new(program).args(args).output().unwrap();
            assert!(output.status.success(), "{program}: {}", String::from_utf8_lossy(&output.stderr));
        };
        let name = format!("RepoTidyTest{}", std::process::id());
        let image = tree("disk").join("disk.dmg");
        let image_path = image.to_str().unwrap();
        run("/usr/bin/hdiutil", &["create", "-quiet", "-size", "60m", "-fs", "APFS", "-volname", &name, image_path]);
        run("/usr/bin/hdiutil", &["attach", "-quiet", image_path]);
        let disk = PathBuf::from("/Volumes").join(&name);
        let home = disk.join("Users/someone");
        for project in [disk.join("work/shop"), home.join("code/blog")] {
            write(project.join("package.json"), 2);
            write(project.join("src.js"), 100);
            write(project.join("node_modules/blob"), 3_000_000);
        }

        let mut state = CleanupState::default();
        state.start(None, Some(home.clone()));
        state.wait();
        let mut found = paths(&state, Category::NodeModules);
        found.retain(|path| path.starts_with(&disk));
        found.sort();
        let trashed = found.first().map(|path| crate::system::move_to_trash(path));
        let gone = !home.join("code/blog/node_modules").exists();
        let code_kept = home.join("code/blog/src.js").exists() && home.join("code/blog/package.json").exists();
        run("/usr/bin/hdiutil", &["detach", "-quiet", "-force", disk.to_str().unwrap()]);
        fs::remove_dir_all(image.parent().unwrap()).unwrap();

        assert_eq!(found, [home.join("code/blog/node_modules"), disk.join("work/shop/node_modules")]);
        assert_eq!(trashed, Some(Ok(())));
        assert!(gone && code_kept, "only the dependency folder moves");
    }
}
