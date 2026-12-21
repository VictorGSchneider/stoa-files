//! `stoa-sift watch`: run the enabled rules when a watched folder changes.
//! Looks at the folders' mtime instead of inotify, which says nothing on
//! rclone mounts (as the Python version does).
use crate::journal::{Move, Store};
use crate::paths::expand;
use crate::plan::SETTLE;
use std::collections::{BTreeMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

#[derive(Default)]
pub struct Watcher {
    last: BTreeMap<PathBuf, (i64, i64)>,
    again: f64,
    told: HashSet<String>,
}

impl Watcher {
    /// One look at the folders at time `now`. When the rules ran, returns
    /// the moves and the problems not reported before.
    pub fn tick(
        &mut self,
        store: &Store,
        now: f64,
        settle: f64,
    ) -> Option<(Vec<Move>, Vec<String>)> {
        let folders: HashSet<PathBuf> = store
            .load()
            .into_iter()
            .filter(|r| r.enabled)
            .map(|r| expand(&r.folder, &store.home))
            .collect();
        let seen: BTreeMap<PathBuf, (i64, i64)> = folders
            .into_iter()
            .filter_map(|f| {
                std::fs::metadata(&f)
                    .ok()
                    .map(|m| (f, (m.mtime(), m.mtime_nsec())))
            })
            .collect();
        let changed = seen != self.last;
        // A change needs a second look once the files settled; the hourly
        // one is for "not changed for N days".
        if !changed && !(self.again > 0.0 && now >= self.again) {
            return None;
        }
        self.again = now + if changed { SETTLE + 2.0 } else { 3600.0 };
        self.last = seen;
        let (done, problems) = store.run_enabled(settle);
        let fresh: Vec<String> = problems
            .into_iter()
            .filter(|p| self.told.insert(p.clone()))
            .collect();
        Some((done, fresh))
    }
}

/// The service loop: a look every `every`, one line per move or problem.
pub fn watch(store: &Store, every: std::time::Duration) -> ! {
    let mut w = Watcher::default();
    loop {
        if let Some((done, problems)) = w.tick(store, crate::paths::now(), SETTLE) {
            for m in done {
                println!("{} → {}  ({})", m.from.display(), m.to.display(), m.rule);
            }
            for p in problems {
                println!("{p}");
            }
        }
        std::thread::sleep(every);
    }
}
