//! Confirms and moves the selected folders to the Trash.

use objc2::MainThreadOnly;
use repotidy_core::format;

use crate::cleanup_state::Category;
use crate::cleanup_window::CleanupWindow;
use crate::{dialogs, menu_text, strings, system};

/// Folders named in the confirmation before it switches to "and N more".
const MAX_NAMED: usize = 8;

pub fn confirm_and_trash(window: &CleanupWindow) {
    let mtm = window.mtm();
    let selection = window.selection();
    if selection.is_empty() {
        return;
    }
    let total = format::bytes(selection.iter().map(|item| item.bytes).sum());
    let mut lines: Vec<String> = selection
        .iter()
        .take(MAX_NAMED)
        .map(|item| format!("{} · {}", format::bytes(item.bytes), menu_text::short_path(&item.path)))
        .collect();
    if selection.len() > MAX_NAMED {
        lines.push(strings::and_more(selection.len() - MAX_NAMED));
    }
    let note = if window.category() == Category::Cache { strings::TRASH_NOTE_CACHE } else { strings::TRASH_NOTE_ARTIFACT };
    let body = format!("{}\n\n{note}", lines.join("\n"));
    if !dialogs::ask(mtm, &strings::trash_title(selection.len(), &total), &body, strings::CONFIRM_TRASH, Some(strings::CANCEL), true) {
        return;
    }

    // The window and the dialog may have been open for a while: look for
    // servers started since, right before acting.
    window.refresh_running();
    let mut problems = Vec::new();
    for item in &selection {
        let result = if window.is_locked(item) {
            Err(strings::LOCKED_BY_SERVER.to_owned())
        } else if !item.is_still_deletable() {
            Err(strings::NO_LONGER_DELETABLE.to_owned())
        } else {
            system::move_to_trash(&item.path)
        };
        match result {
            Ok(()) => window.forget(item),
            Err(error) => problems.push(format!("{}: {error}", menu_text::short_path(&item.path))),
        }
    }
    window.refresh();
    if !problems.is_empty() {
        dialogs::inform(mtm, strings::TRASH_FAILED_TITLE, &problems.join("\n"));
    }
}
