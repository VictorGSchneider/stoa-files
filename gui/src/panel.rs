//! The right-hand panel: what is under the cursor, Inspect for files,
//! Footprint and Sift for folders. Slow work runs on threads; results come
//! back through `deliver`, tagged with the generation they were asked for.
use files_core::footprint::{self, Node};
use files_core::inspect::{self, FileReport};
use files_sift::{Step, Store};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub enum Done {
    File(Box<FileReport>),
    Sums(Vec<(&'static str, String)>),
    Measured(PathBuf, Node),
    Plan(Vec<Step>, Vec<files_sift::Move>, Vec<files_sift::Rule>),
    Ran(Vec<String>),
    Failed(String),
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub target: Option<PathBuf>,
    pub is_dir: bool,
    pub generation: u64,
    pub report: Option<FileReport>,
    pub sums: Vec<(&'static str, String)>,
    pub sums_busy: bool,
    pub measuring: bool,
    /// Measured folders; a folder inside one is found in its subtree.
    pub measured: HashMap<PathBuf, Node>,
    pub plan: Vec<Step>,
    /// The Sift rules that watch this folder.
    pub rules: Vec<files_sift::Rule>,
    /// The last moves out of this folder, newest first.
    pub moves: Vec<files_sift::Move>,
    pub note: String,
    cancel: Arc<AtomicBool>,
}

/// Runs `job` on a thread and hands its result to `deliver` on the UI thread.
pub fn spawn<F>(generation: u64, job: F, deliver: fn(u64, Done))
where
    F: FnOnce() -> Done + Send + 'static,
{
    std::thread::spawn(move || {
        let done = job();
        let _ = slint::invoke_from_event_loop(move || deliver(generation, done));
    });
}

impl Panel {
    /// The cursor moved: start over for `target`. Returns false if nothing changed.
    pub fn retarget(&mut self, target: Option<PathBuf>, deliver: fn(u64, Done)) -> bool {
        if target == self.target {
            return false;
        }
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation += 1;
        self.target = target.clone();
        self.report = None;
        self.sums.clear();
        self.sums_busy = false;
        self.measuring = false;
        self.plan.clear();
        self.rules.clear();
        self.moves.clear();
        self.note.clear();
        let Some(t) = target else { return true };
        self.is_dir = t.is_dir();
        let g = self.generation;
        if self.is_dir {
            let store = Store::from_env();
            spawn(
                g,
                move || {
                    let rules = store.load();
                    let moves = store
                        .history(500)
                        .into_iter()
                        .filter(|m| m.from.parent() == Some(t.as_path()))
                        .take(6)
                        .collect();
                    let mine = rules
                        .iter()
                        .filter(|r| files_sift::expand(&r.folder, &store.home) == t)
                        .cloned()
                        .collect();
                    Done::Plan(
                        files_sift::plan(&rules, &t, files_sift::now(), &store.home),
                        moves,
                        mine,
                    )
                },
                deliver,
            );
        } else {
            spawn(
                g,
                move || {
                    inspect::inspect_file(&t)
                        .map_or_else(|e| Done::Failed(e.to_string()), |r| Done::File(Box::new(r)))
                },
                deliver,
            );
        }
        true
    }

    pub fn checksums(&mut self, deliver: fn(u64, Done)) {
        let Some(t) = self
            .target
            .clone()
            .filter(|_| !self.is_dir && !self.sums_busy)
        else {
            return;
        };
        self.sums_busy = true;
        let c = self.cancel.clone();
        spawn(
            self.generation,
            move || match inspect::sums(&t, &|| c.load(Ordering::Relaxed)) {
                Ok(s) => Done::Sums(s),
                Err(e) => Done::Failed(e.to_string()),
            },
            deliver,
        );
    }

    pub fn measure(&mut self, deliver: fn(u64, Done)) {
        let Some(t) = self
            .target
            .clone()
            .filter(|_| self.is_dir && !self.measuring)
        else {
            return;
        };
        self.measuring = true;
        let c = self.cancel.clone();
        spawn(
            self.generation,
            move || match footprint::scan(&t, &|| c.load(Ordering::Relaxed)) {
                Ok(n) => {
                    let _ = footprint::remember(&n, files_sift::now());
                    Done::Measured(t, n)
                }
                Err(_) => Done::Failed("measuring stopped".into()),
            },
            deliver,
        );
    }

    pub fn run_sift(&mut self, deliver: fn(u64, Done)) {
        let steps: Vec<Step> = self
            .plan
            .iter()
            .filter(|s| s.rule.is_some())
            .cloned()
            .collect();
        if steps.is_empty() {
            return;
        }
        let t = self.target.clone();
        spawn(
            self.generation,
            move || {
                let store = Store::from_env();
                let (done, mut problems) = store.run(&steps);
                problems.insert(0, format!("{} moved", done.len()));
                drop(t);
                Done::Ran(problems)
            },
            deliver,
        );
    }

    /// Undo one move, then look again.
    pub fn undo(&mut self, id: String, deliver: fn(u64, Done)) {
        spawn(
            self.generation,
            move || match Store::from_env().undo(&id) {
                Ok(back) => Done::Ran(vec![format!(
                    "put back: {}",
                    back.file_name().unwrap_or_default().to_string_lossy()
                )]),
                Err(e) => Done::Failed(e.0),
            },
            deliver,
        );
    }

    /// Stop what is running for the current target.
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation += 1;
        self.sums_busy = false;
        self.measuring = false;
    }

    /// Forget the target so the next `retarget` loads it again.
    pub fn reload(&mut self) {
        self.target = None;
    }

    /// A result arrived. Returns true if it is for what is shown now.
    pub fn accept(&mut self, generation: u64, done: Done) -> bool {
        if let Done::Measured(p, n) = done {
            self.measuring &= generation != self.generation;
            self.measured.insert(p, n);
            return true;
        }
        if generation != self.generation {
            return false;
        }
        match done {
            Done::File(r) => self.report = Some(*r),
            Done::Sums(s) => {
                self.sums = s;
                self.sums_busy = false;
            }
            Done::Plan(p, m, r) => {
                self.plan = p;
                self.rules = r;
                self.moves = m;
            }
            Done::Ran(msgs) => self.note = msgs.join(" · "),
            Done::Failed(m) => {
                self.note = m;
                self.sums_busy = false;
                self.measuring = false;
            }
            Done::Measured(..) => unreachable!(),
        }
        true
    }

    /// The measured tree for `path`, here or inside a measured parent.
    pub fn node_for(&self, path: &Path) -> Option<&Node> {
        if let Some(n) = self.measured.get(path) {
            return Some(n);
        }
        let (root, mut n) = self.measured.iter().find(|(k, _)| path.starts_with(k))?;
        for part in path.strip_prefix(root).ok()?.components() {
            n = n
                .children
                .iter()
                .find(|c| c.path.file_name() == Some(part.as_os_str()))?;
        }
        Some(n)
    }
}
