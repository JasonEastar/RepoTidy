//! repotidy-core: UI-free logic shared by the menu bar app.
//!
//! Listening TCP ports and their processes, safe termination, memory hogs,
//! Docker port mapping, and disk cleanup of regenerable folders.

pub mod classify;
pub mod cleanup;
pub mod disk;
pub mod docker;
pub mod format;
mod git_index;
pub mod guard;
pub mod kill;
pub mod netif;
pub mod process;
pub mod project;
pub mod scan;
mod sys;

pub use guard::Blocked;
pub use kill::{KillError, Signal};
pub use process::{HeavyProcess, ProcessRef, heavy_processes};
pub use scan::{Server, scan};
