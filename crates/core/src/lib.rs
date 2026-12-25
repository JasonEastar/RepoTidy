//! repotidy-core: UI-free logic shared by the menu bar app.
//!
//! Today: listening TCP ports + owning process facts + safe termination.
//! Later: disk cleanup of dependency folders reuses `project` and `format`.

pub mod classify;
pub mod format;
pub mod guard;
pub mod kill;
pub mod project;
pub mod scan;
mod sys;

pub use guard::Blocked;
pub use kill::{KillError, Signal};
pub use scan::{Server, scan};
