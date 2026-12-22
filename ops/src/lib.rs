//! File operations: copy, move, Trash and undo, one job at a time on a
//! worker thread. Nothing is replaced without the old item going to the Trash.
mod names;
mod queue;
mod run;

pub use queue::{JobId, OpEvent, Queue};
pub use run::{run, run_with};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum Job {
    Copy {
        sources: Vec<PathBuf>,
        dest: PathBuf,
    },
    Move {
        sources: Vec<PathBuf>,
        dest: PathBuf,
    },
    Trash(Vec<PathBuf>),
    Undo(Undo),
}

impl Job {
    pub fn verb(&self) -> &'static str {
        match self {
            Job::Copy { .. } => "Copying",
            Job::Move { .. } => "Moving",
            Job::Trash(_) => "Moving to the Trash",
            Job::Undo(_) => "Undoing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Skip,
    /// Keep the old one and give the new one a numbered name.
    KeepBoth,
    /// The old one goes to the Trash; two folders merge instead.
    Replace,
    Cancel,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_items: usize,
    pub total_items: usize,
    pub current: PathBuf,
}

/// What it takes to put things back as they were before a job.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Undo {
    /// New items: undo trashes them.
    pub made: Vec<PathBuf>,
    /// (from, to): undo moves each back.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// (original place, where it lies in the Trash): undo restores.
    pub trashed: Vec<(PathBuf, PathBuf)>,
}

impl Undo {
    pub fn is_empty(&self) -> bool {
        self.made.is_empty() && self.moved.is_empty() && self.trashed.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub undo: Undo,
    pub errors: Vec<String>,
    pub cancelled: bool,
    /// Items that went to a cloud's own trash (rclone): undo cannot bring them back.
    pub in_cloud_trash: Vec<PathBuf>,
}

/// How a job talks to whoever started it.
pub trait Hooks {
    fn progress(&mut self, _p: &Progress) {}
    /// `dst` exists; `dir` when both are folders. The bool is "for all".
    fn conflict(&mut self, src: &Path, dst: &Path, dir: bool) -> (Choice, bool);
    fn cancelled(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Moves copy and remove as if across disks (for tests).
    pub force_copy: bool,
}
