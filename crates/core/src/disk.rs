//! Disk usage of a directory tree, and the well-known tool caches.

use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Bytes actually allocated on disk under `path` (like `du`): sparse files
/// and hard links count once, symlinks are not followed. Unreadable entries
/// are skipped. Returns early with a partial sum when `cancel` is set.
pub fn dir_size(path: &Path, cancel: &AtomicBool) -> u64 {
    let mut seen_links = HashSet::new();
    let mut total = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            // DirEntry::metadata does not follow symlinks.
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                pending.push(entry.path());
            }
            // pnpm and friends hard-link one file into many trees.
            if meta.nlink() > 1 && !meta.is_dir() && !seen_links.insert((meta.dev(), meta.ino())) {
                continue;
            }
            total += meta.blocks() * 512;
        }
    }
    total
}

/// A cache directory that its tool rebuilds on demand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCache {
    pub label: &'static str,
    pub path: PathBuf,
}

/// (label, path relative to home). Only caches: nothing here holds settings,
/// credentials or anything a tool cannot download or rebuild again.
const TOOL_CACHES: &[(&str, &str)] = &[
    ("Xcode DerivedData", "Library/Developer/Xcode/DerivedData"),
    ("Simulator caches", "Library/Developer/CoreSimulator/Caches"),
    ("Gradle caches", ".gradle/caches"),
    ("npm cache", ".npm/_cacache"),
    ("Yarn cache", "Library/Caches/Yarn"),
    ("pnpm cache", "Library/Caches/pnpm"),
    ("Homebrew downloads", "Library/Caches/Homebrew"),
    ("pip cache", "Library/Caches/pip"),
    ("CocoaPods cache", "Library/Caches/CocoaPods"),
    ("Cargo registry cache", ".cargo/registry/cache"),
];

/// The tool caches that exist under `home`.
pub fn tool_caches(home: &Path) -> Vec<ToolCache> {
    TOOL_CACHES
        .iter()
        .map(|&(label, relative)| ToolCache { label, path: home.join(relative) })
        // A symlinked cache would be sized through the link while trashing
        // removes only the link: list real directories only.
        .filter(|cache| cache.path.symlink_metadata().is_ok_and(|meta| meta.is_dir()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("repotidy-disk-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    const NO_CANCEL: AtomicBool = AtomicBool::new(false);

    #[test]
    fn sums_nested_files_by_allocated_blocks() {
        let dir = temp("sum");
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("one.bin"), vec![1u8; 100_000]).unwrap();
        fs::write(dir.join("a/b/two.bin"), vec![2u8; 300_000]).unwrap();
        let size = dir_size(&dir, &NO_CANCEL);
        // Block rounding and directory entries add a little on top.
        assert!((400_000..500_000).contains(&size), "{size}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hard_links_count_once_and_symlinks_are_not_followed() {
        let dir = temp("links");
        let outside = temp("links-outside");
        fs::write(outside.join("huge.bin"), vec![0u8; 2_000_000]).unwrap();
        fs::write(dir.join("file.bin"), vec![3u8; 200_000]).unwrap();
        fs::hard_link(dir.join("file.bin"), dir.join("same-file.bin")).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("link-out")).unwrap();
        let size = dir_size(&dir, &NO_CANCEL);
        assert!((200_000..260_000).contains(&size), "{size}");
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn missing_directory_is_zero_and_cancel_stops_early() {
        assert_eq!(dir_size(Path::new("/definitely/not/here"), &NO_CANCEL), 0);
        let dir = temp("cancel");
        fs::write(dir.join("f"), vec![0u8; 50_000]).unwrap();
        assert_eq!(dir_size(&dir, &AtomicBool::new(true)), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_only_caches_that_exist() {
        let home = temp("home");
        fs::create_dir_all(home.join(".npm/_cacache")).unwrap();
        fs::create_dir_all(home.join("Library/Developer/Xcode/DerivedData")).unwrap();
        fs::write(home.join(".gradle"), "a file, not a directory").unwrap();
        fs::create_dir_all(home.join("elsewhere")).unwrap();
        fs::create_dir_all(home.join("Library/Caches")).unwrap();
        std::os::unix::fs::symlink(home.join("elsewhere"), home.join("Library/Caches/pip")).unwrap();
        let labels: Vec<_> = tool_caches(&home).into_iter().map(|cache| cache.label).collect();
        assert_eq!(labels, ["Xcode DerivedData", "npm cache"]);
        fs::remove_dir_all(home).unwrap();
    }
}
