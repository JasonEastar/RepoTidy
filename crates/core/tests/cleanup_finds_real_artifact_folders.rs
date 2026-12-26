//! Cleanup scan against a real directory tree on disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use repotidy_core::cleanup::{Artifact, default_roots, find, is_regenerable, is_valid_root};
use repotidy_core::disk::dir_size;

struct Tree(PathBuf);

impl Tree {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("repotidy-cleanup-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir.canonicalize().unwrap())
    }
    fn file(&self, rel: &str, bytes: usize) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }
    fn scan(&self) -> Vec<Artifact> {
        let mut found = Vec::new();
        find(&self.0, &AtomicBool::new(false), &mut |artifact| found.push(artifact));
        found.sort_by(|a, b| a.path.cmp(&b.path));
        found
    }
    fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.0).unwrap().to_string_lossy().into_owned()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn finds_artifacts_next_to_their_project_marker() {
    let tree = Tree::new("markers");
    tree.file("shop/package.json", 10);
    tree.file("shop/node_modules/react/index.js", 150_000);
    tree.file("shop/.next/cache/blob", 40_000);
    tree.file("api/Cargo.toml", 10);
    tree.file("api/target/debug/api", 300_000);
    tree.file("ml/requirements.txt", 10);
    tree.file("ml/.venv/lib/site.py", 20_000);
    tree.file("ios/Podfile.lock", 10);
    tree.file("ios/Pods/Lib/a.m", 20_000);

    let found = tree.scan();
    let paths: Vec<_> = found.iter().map(|artifact| tree.relative(&artifact.path)).collect();
    assert_eq!(paths, ["api/target", "ios/Pods", "ml/.venv", "shop/.next", "shop/node_modules"]);

    let modules = &found[4];
    assert_eq!(modules.project_name(), "shop");
    assert_eq!(modules.dir_name(), "node_modules");
    assert_eq!(modules.project_root, tree.0.join("shop"));
    let bytes = dir_size(&modules.path, &AtomicBool::new(false));
    assert!((150_000..200_000).contains(&bytes), "{bytes}");
}

#[test]
fn lookalike_folders_without_a_marker_are_left_alone() {
    let tree = Tree::new("lookalike");
    tree.file("archery/target/scores.csv", 5_000); // no Cargo.toml
    tree.file("notes/venv/readme.txt", 5_000); // no python marker
    tree.file("misc/node_modules/x.js", 5_000); // no package.json
    assert_eq!(tree.scan(), []);
}

#[test]
fn nested_projects_are_found_but_artifacts_are_not_entered() {
    let tree = Tree::new("nested");
    tree.file("mono/package.json", 10);
    tree.file("mono/node_modules/dep/package.json", 10);
    tree.file("mono/node_modules/dep/node_modules/inner/i.js", 9_000);
    tree.file("mono/packages/web/package.json", 10);
    tree.file("mono/packages/web/node_modules/w.js", 9_000);

    let paths: Vec<_> = tree.scan().iter().map(|artifact| tree.relative(&artifact.path)).collect();
    assert_eq!(paths, ["mono/node_modules", "mono/packages/web/node_modules"]);
}

#[test]
fn hidden_folders_and_symlinks_are_not_scanned() {
    let tree = Tree::new("hidden");
    tree.file(".cache/proj/package.json", 10);
    tree.file(".cache/proj/node_modules/a.js", 9_000);
    tree.file("real/package.json", 10);
    tree.file("real/node_modules/a.js", 9_000);
    std::os::unix::fs::symlink(tree.0.join("real"), tree.0.join("alias")).unwrap();

    let paths: Vec<_> = tree.scan().iter().map(|artifact| tree.relative(&artifact.path)).collect();
    assert_eq!(paths, ["real/node_modules"]);
}

#[test]
fn idle_time_ignores_artifact_churn() {
    let tree = Tree::new("idle");
    tree.file("old/package.json", 10);
    tree.file("old/node_modules/fresh.js", 10);
    let long_ago = SystemTime::now() - Duration::from_secs(90 * 86_400);
    let stamp = |rel: &str| fs::File::open(tree.0.join(rel)).unwrap().set_modified(long_ago).unwrap();
    stamp("old/package.json");

    let artifact = &tree.scan()[0];
    // node_modules was touched just now, yet the project itself is 90 days stale.
    let days = artifact.idle_secs.unwrap() / 86_400;
    assert!((89..=91).contains(&days), "{days}");
}

#[test]
fn cancelled_scan_reports_nothing() {
    let tree = Tree::new("cancel");
    tree.file("shop/package.json", 10);
    tree.file("shop/node_modules/a.js", 10);
    let mut found = Vec::new();
    find(&tree.0, &AtomicBool::new(true), &mut |artifact| found.push(artifact));
    assert!(found.is_empty());
}

#[test]
fn app_bundles_are_never_entered() {
    let tree = Tree::new("bundles");
    tree.file("Tool.app/Contents/Resources/app/package.json", 10);
    tree.file("Tool.app/Contents/Resources/app/node_modules/a.js", 9_000);
    tree.file("Sdk.framework/Versions/A/package.json", 10);
    tree.file("Sdk.framework/Versions/A/node_modules/a.js", 9_000);
    assert_eq!(tree.scan(), []);
}

#[test]
fn only_project_folders_are_accepted_as_scan_roots() {
    let home = Some(Path::new("/Users/dev"));
    let valid = |root: &str| is_valid_root(Path::new(root), home);
    assert!(valid("/Users/dev/code"));
    assert!(valid("/Users/dev/Documents/WorkSpace"));
    assert!(valid("/Volumes/work/code"));

    assert!(!valid("/"), "whole disk");
    assert!(!valid("/Users/dev"), "home reaches Library and cloud folders");
    assert!(!valid("/Users/dev/Library/Application Support"));
    assert!(!valid("/Applications"));
    assert!(!valid("/Applications/Tool.app/Contents/Resources"));
    assert!(!valid("/Users/dev/Apps/Tool.app/Contents"));
    assert!(!valid("/opt/homebrew/lib"));
    assert!(!valid("/Volumes/work"), "a whole external volume");
    assert!(!valid("/Users/dev/code/shop/node_modules"), "inside an artifact");
    assert!(!valid("/Users/dev/code/api/target/debug"));
    assert!(!valid("relative/path"));
}

#[test]
fn default_roots_are_the_visible_project_folders_of_home() {
    // The temp dir resolves under /private, which is refused as a system
    // location, so use a throwaway folder in the real home instead.
    let home = std::env::home_dir().unwrap().join(format!("repotidy-test-home-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    for dir in ["Documents", "develop", "my_app", "Library", "Movies", "Applications", ".config", "node_modules"] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }
    fs::write(home.join("notes.txt"), "").unwrap();
    std::os::unix::fs::symlink(home.join("develop"), home.join("alias")).unwrap();
    let mut roots = default_roots(&home);
    roots.retain(|root| root.starts_with(&home)); // External disks of this machine.
    fs::remove_dir_all(&home).unwrap();
    assert_eq!(roots, [home.join("Documents"), home.join("develop"), home.join("my_app")]);
}

#[test]
fn folders_committed_to_git_are_not_regenerable() {
    let tree = Tree::new("tracked");
    for project in ["ignored", "committed"] {
        tree.file(&format!("{project}/package.json"), 10);
        tree.file(&format!("{project}/node_modules/a.js"), 10);
    }
    let modules = |project: &str| tree.0.join(project).join("node_modules");
    assert!(is_regenerable(&modules("committed")), "no repository yet");

    let git = |args: &[&str]| {
        let status = std::process::Command::new("/usr/bin/git").arg("-C").arg(&tree.0).args(args).status().unwrap();
        assert!(status.success());
    };
    git(&["init", "-q"]);
    assert!(is_regenerable(&modules("committed")), "nothing staged yet");
    tree.file("a-first/long/shared/prefix/one.txt", 1);
    tree.file("a-first/long/shared/prefix/two.txt", 1);
    git(&["add", "-f", "a-first", "committed", "ignored/package.json"]);
    // Every index format git writes: 2 is the default, 4 compresses names,
    // 3 appears as soon as an entry carries an extended flag.
    for version in ["2", "4"] {
        git(&["update-index", "--index-version", version]);
        assert!(!is_regenerable(&modules("committed")), "index version {version}");
        assert!(is_regenerable(&modules("ignored")), "index version {version}");
    }
    git(&["update-index", "--index-version", "2"]);
    git(&["add", "--intent-to-add", "-f", "ignored/node_modules"]);
    assert_eq!(fs::read(tree.0.join(".git/index")).unwrap()[7], 3);
    assert!(!is_regenerable(&modules("ignored")), "index version 3");
    git(&["rm", "-rq", "--cached", "ignored/node_modules"]);
    assert!(is_regenerable(&modules("ignored")));

    let index = fs::read(tree.0.join(".git/index")).unwrap();
    fs::write(tree.0.join(".git/index"), &index[..80]).unwrap();
    assert!(!is_regenerable(&modules("ignored")), "a damaged index means hands off");
    fs::write(tree.0.join(".git/index"), index).unwrap();

    fs::remove_file(tree.0.join("ignored/package.json")).unwrap();
    assert!(!is_regenerable(&modules("ignored")), "marker is gone");
    assert!(!is_regenerable(&tree.0.join("missing/node_modules")));
}

#[test]
fn idle_time_sees_edits_anywhere_in_the_project() {
    let tree = Tree::new("activity");
    let days = |project: &str| {
        let found = tree.scan();
        found.iter().find(|artifact| artifact.project_root == tree.0.join(project)).unwrap().idle_secs.unwrap() / 86_400
    };
    let age = |rel: &str, days: u64| {
        let stamp = SystemTime::now() - Duration::from_secs(days * 86_400 + 60);
        fs::File::open(tree.0.join(rel)).unwrap().set_modified(stamp).unwrap();
    };
    // Edited deep inside, while everything at the top is old.
    tree.file("deep/package.json", 10);
    tree.file("deep/node_modules/a.js", 10);
    tree.file("deep/src/pages/home.js", 10);
    age("deep/package.json", 200);
    age("deep/src/pages/home.js", 3);
    assert_eq!(days("deep"), 3);
    // Browsing the folder in Finder is not work.
    tree.file("deep/.DS_Store", 10);
    assert_eq!(days("deep"), 3);

    // The iOS part of an app is as fresh as the app.
    tree.file("mobile/package.json", 10);
    tree.file("mobile/src/app.js", 10);
    tree.file("mobile/ios/Podfile.lock", 10);
    tree.file("mobile/ios/Pods/a.m", 10);
    age("mobile/package.json", 100);
    age("mobile/ios/Podfile.lock", 100);
    age("mobile/src/app.js", 5);
    assert_eq!(days("mobile/ios"), 5);

    // Work on one package keeps the whole repository fresh.
    fs::create_dir_all(tree.0.join("mono/.git")).unwrap();
    tree.file("mono/apps/web/package.json", 10);
    tree.file("mono/apps/web/node_modules/a.js", 10);
    tree.file("mono/libs/core.ts", 10);
    age("mono/apps/web/package.json", 300);
    age("mono/libs/core.ts", 7);
    assert_eq!(days("mono/apps/web"), 7);
}
