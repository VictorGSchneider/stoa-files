//! Folder rules with preview and undo: a port of StoaLinux's
//! `stoa_sift/core.py`, reading and writing the same files.
//!
//! Promises: never overwrites ("name (2)"); never touches folders, links,
//! hidden files, downloads in progress or files changed in the last seconds;
//! every move is journaled before it happens.
mod draft;
mod journal;
mod paths;
mod plan;
mod rule;
mod watch;

pub use draft::{draft_prompt, from_draft};
pub use journal::{Move, Store};
pub use paths::{expand, fnmatch, now, tilde};
pub use plan::{
    SETTLE, Step, destination, free_name, kind_of, mismatch, move_file, plan, plan_with,
};
pub use rule::{FIELDS, Rule, RuleError, TYPES};
pub use watch::{Watcher, watch};
