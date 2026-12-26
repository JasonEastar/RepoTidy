//! Answers "does git track files in this folder?" by reading the index file.
//!
//! Reading it directly keeps the app independent of an installed `git`: on a
//! Mac without the Command Line Tools `/usr/bin/git` only opens an installer.
//! Format: <https://git-scm.com/docs/index-format>, versions 2 to 4.

use std::path::{Component, Path, PathBuf};

/// True when `path` holds committed or staged files. Also true whenever the
/// answer is unclear: the caller is about to delete the folder.
pub fn has_tracked_files(path: &Path) -> bool {
    let Some((work_tree, git_dir)) = path.ancestors().skip(1).find_map(|dir| Some((dir, git_dir(dir)?))) else {
        return false;
    };
    let index = match std::fs::read(git_dir.join("index")) {
        Ok(index) => index,
        Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
    };
    // A split index keeps most entries in another file.
    let split = std::fs::read_dir(&git_dir)
        .is_ok_and(|entries| entries.flatten().any(|entry| entry.file_name().to_string_lossy().starts_with("sharedindex.")));
    let Ok(folder) = path.strip_prefix(work_tree) else { return true };
    split || tracked_paths(&index).is_none_or(|paths| paths.iter().any(|tracked| is_inside(tracked, folder)))
}

/// `.git` is a folder, or a file pointing to one (worktrees, submodules).
fn git_dir(dir: &Path) -> Option<PathBuf> {
    let dot_git = dir.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let pointer = std::fs::read_to_string(dot_git).ok()?;
    Some(dir.join(pointer.strip_prefix("gitdir:")?.trim()))
}

fn is_inside(tracked: &[u8], folder: &Path) -> bool {
    let mut parts = tracked.split(|&byte| byte == b'/');
    folder.components().all(|component| {
        let Component::Normal(name) = component else { return false };
        let name = name.as_encoded_bytes();
        // git may store accented names in another Unicode form than the disk
        // does: treat any two non-ASCII names as possibly equal.
        parts.next().is_some_and(|part| part.eq_ignore_ascii_case(name) || (!part.is_ascii() && !name.is_ascii()))
    })
}

/// Every path in the index, or None when it does not parse cleanly.
fn tracked_paths(index: &[u8]) -> Option<Vec<Vec<u8>>> {
    /// Stat data and SHA-1 before the flags of an entry.
    const FLAGS_AT: usize = 60;
    let u16_at = |at: usize| Some(u16::from_be_bytes(index.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_be_bytes(index.get(at..at + 4)?.try_into().ok()?));

    let version = u32_at(4)?;
    if index.get(..4)? != b"DIRC" || !(2..=4).contains(&version) {
        return None;
    }
    let count = u32_at(8)?;
    let mut paths: Vec<Vec<u8>> = Vec::new();
    let mut at = 12;
    for _ in 0..count {
        let flags = u16_at(at + FLAGS_AT)?;
        let extended = version >= 3 && flags & 0x4000 != 0;
        let mut name_at = at + FLAGS_AT + if extended { 4 } else { 2 };
        let mut path = Vec::new();
        if version == 4 {
            // Names are stored as "drop N bytes of the previous name, add this".
            let mut byte = *index.get(name_at)?;
            let mut dropped = usize::from(byte & 0x7f);
            while byte & 0x80 != 0 {
                name_at += 1;
                byte = *index.get(name_at)?;
                dropped = ((dropped + 1) << 7) | usize::from(byte & 0x7f);
            }
            name_at += 1;
            let previous = paths.last().map_or(&[][..], Vec::as_slice);
            path.extend_from_slice(previous.get(..previous.len().checked_sub(dropped)?)?);
        }
        let length = index.get(name_at..)?.iter().position(|&byte| byte == 0)?;
        path.extend_from_slice(&index[name_at..name_at + length]);
        // The stored length catches misreads, e.g. repositories using SHA-256.
        let stored = usize::from(flags & 0x0fff);
        if path.is_empty() || (stored < 0x0fff && stored != path.len()) {
            return None;
        }
        let end = name_at + length;
        // Versions 2 and 3 pad each entry with 1 to 8 NULs to a multiple of 8.
        at = if version == 4 { end + 1 } else { at + ((end - at + 8) & !7) };
        paths.push(path);
    }
    Some(paths)
}
