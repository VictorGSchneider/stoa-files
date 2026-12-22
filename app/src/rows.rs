//! All entries of the open folder, and the order and filter the view asks
//! for. The UI only ever receives the rows on screen (`window`), because the
//! software renderer breaks on positions past ~32000 px.
//!
//! Everything here runs on the UI thread, so it is incremental: a batch or a
//! change is merged in by binary search, a width change does not re-sort, and
//! columns whose sort key is text get that key computed once per entry.
use files_core::columns::{ColumnId, cell, compare, natural_cmp};
use files_core::entry::Entry;
use files_core::view::ViewConfig;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Rows {
    entries: Vec<Entry>,
    /// Text sort key per entry, for columns compared by their text.
    keys: Vec<&'static str>,
    /// Entries replaced or removed since the last compaction.
    dead: Vec<bool>,
    dead_count: usize,
    by_path: HashMap<PathBuf, u32>,
    order: Vec<u32>,
    view: ViewConfig,
    columns: Vec<ColumnId>,
}

fn text_keyed(c: ColumnId) -> bool {
    matches!(
        c,
        ColumnId::Owner | ColumnId::Group | ColumnId::Mime | ColumnId::Extension
    )
}

/// Extensions are few: keep one copy of each for the life of the process.
fn intern(s: String) -> &'static str {
    use std::sync::{Mutex, OnceLock};
    static T: OnceLock<Mutex<std::collections::HashSet<&'static str>>> = OnceLock::new();
    let mut t = T.get_or_init(Default::default).lock().expect("intern");
    if let Some(&k) = t.get(s.as_str()) {
        return k;
    }
    let k: &'static str = Box::leak(s.into_boxed_str());
    t.insert(k);
    k
}

impl Rows {
    pub fn new(view: &ViewConfig) -> Rows {
        let mut r = Rows {
            entries: vec![],
            keys: vec![],
            dead: vec![],
            dead_count: 0,
            by_path: HashMap::new(),
            order: vec![],
            view: view.clone(),
            columns: vec![],
        };
        r.set_view(view);
        r
    }

    fn shown(&self, i: u32) -> bool {
        !self.dead[i as usize] && (self.view.show_hidden || !self.entries[i as usize].hidden)
    }

    fn cmp(&self, a: u32, b: u32) -> Ordering {
        let (ea, eb) = (&self.entries[a as usize], &self.entries[b as usize]);
        let spec = &self.view.sort;
        if !text_keyed(spec.col) {
            return compare(spec, ea, eb);
        }
        if spec.dirs_first && ea.is_dir() != eb.is_dir() {
            return if ea.is_dir() {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let o = self.keys[a as usize]
            .cmp(self.keys[b as usize])
            .then_with(|| natural_cmp(&ea.name.to_string_lossy(), &eb.name.to_string_lossy()));
        if spec.desc { o.reverse() } else { o }
    }

    fn key_cmp(&self, a: u32, b: u32) -> Ordering {
        let (ea, eb) = (&self.entries[a as usize], &self.entries[b as usize]);
        if self.view.sort.dirs_first && ea.is_dir() != eb.is_dir() {
            return if ea.is_dir() {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        self.keys[a as usize].cmp(self.keys[b as usize])
    }

    fn key_of(&self, e: &Entry) -> &'static str {
        use files_core::users::{group_key, user_key};
        match self.view.sort.col {
            ColumnId::Mime if e.is_dir() => "inode/directory",
            ColumnId::Mime => files_core::mime::mime_of(&e.name),
            ColumnId::Owner => user_key(e.uid).unwrap_or(""),
            ColumnId::Group => group_key(e.gid).unwrap_or(""),
            ColumnId::Extension => intern(cell(ColumnId::Extension, e)),
            _ => "",
        }
    }

    fn rekey(&mut self) {
        self.keys = self.entries.iter().map(|e| self.key_of(e)).collect();
    }

    fn push(&mut self, e: Entry) -> u32 {
        let i = self.entries.len() as u32;
        if let Some(old) = self.by_path.insert(e.path.clone(), i) {
            self.dead[old as usize] = true;
            self.dead_count += 1;
        }
        self.keys.push(self.key_of(&e));
        self.entries.push(e);
        self.dead.push(false);
        i
    }

    fn merge_in(&mut self, mut new: Vec<u32>) {
        new.retain(|&i| self.shown(i));
        new.sort_unstable_by(|&a, &b| self.cmp(a, b));
        let old = std::mem::take(&mut self.order);
        let mut merged = Vec::with_capacity(old.len() + new.len());
        let mut rest = &old[..];
        for n in new {
            let at = rest.partition_point(|&o| self.cmp(o, n) != Ordering::Greater);
            merged.extend_from_slice(&rest[..at]);
            merged.push(n);
            rest = &rest[at..];
        }
        merged.extend_from_slice(rest);
        self.order = merged;
    }

    pub fn extend(&mut self, batch: Vec<Entry>) {
        let new: Vec<u32> = batch.into_iter().map(|e| self.push(e)).collect();
        self.order.retain(|&i| !self.dead[i as usize]);
        self.merge_in(new);
    }

    /// The whole folder again (after the watcher lost events).
    pub fn replace(&mut self, entries: Vec<Entry>) {
        let view = self.view.clone();
        *self = Rows::new(&view);
        self.extend(entries);
    }

    pub fn apply(&mut self, upsert: Vec<Entry>, removed: &[PathBuf]) {
        let mut touched = false;
        for p in removed {
            if let Some(i) = self.by_path.remove(p) {
                self.dead[i as usize] = true;
                self.dead_count += 1;
                touched = true;
            }
        }
        let had_dead = self.dead_count;
        let new: Vec<u32> = upsert
            .into_iter()
            .map(|mut e| {
                // The watcher sends no counts: keep the ones already measured.
                if let Some(old) = self
                    .by_path
                    .get(&e.path)
                    .map(|&i| &self.entries[i as usize])
                {
                    e.items = e.items.or(old.items);
                    e.deep = e.deep.or(old.deep);
                }
                self.push(e)
            })
            .collect();
        if touched || self.dead_count != had_dead {
            self.order.retain(|&i| !self.dead[i as usize]);
        }
        self.merge_in(new);
        if self.dead_count > 1000 && self.dead_count * 2 > self.entries.len() {
            self.compact();
        }
    }

    fn compact(&mut self) {
        let entries: Vec<Entry> = std::mem::take(&mut self.entries)
            .into_iter()
            .zip(std::mem::take(&mut self.dead))
            .filter(|(_, d)| !d)
            .map(|(e, _)| e)
            .collect();
        let view = self.view.clone();
        *self = Rows::new(&view);
        self.extend(entries);
    }

    fn refilter(&mut self) {
        let order: Vec<u32> = (0..self.entries.len() as u32)
            .filter(|&i| self.shown(i))
            .collect();
        self.order = order;
        let mut order = std::mem::take(&mut self.order);
        order.sort_unstable_by(|&a, &b| self.cmp(a, b));
        self.order = order;
    }

    /// Re-sorts only when the order or the filter changed, not for widths.
    pub fn set_view(&mut self, view: &ViewConfig) {
        let old = &self.view.sort;
        let by_name_before = old.col == ColumnId::Name
            && !old.desc
            && old.dirs_first == view.sort.dirs_first
            && !self.order.is_empty();
        let same_filter = self.view.show_hidden == view.show_hidden;
        let resort = self.view.sort != view.sort
            || self.view.show_hidden != view.show_hidden
            || self.order.is_empty();
        let rekey = self.view.sort.col != view.sort.col || self.keys.len() != self.entries.len();
        self.view = view.clone();
        self.columns = view
            .columns
            .iter()
            .filter(|c| c.visible)
            .map(|c| c.id)
            .collect();
        if rekey {
            self.rekey();
        }
        if resort && by_name_before && text_keyed(view.sort.col) && !view.sort.desc && same_filter {
            // Already in name order: a stable sort on the key alone keeps
            // names ordered within each key, without comparing names.
            let mut order = std::mem::take(&mut self.order);
            order.sort_by(|&a, &b| self.key_cmp(a, b));
            self.order = order;
        } else if resort {
            self.refilter();
        }
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Text of the visible columns for rows `first..first+count` (clamped).
    pub fn window(&self, first: usize, count: usize) -> Vec<Vec<String>> {
        let end = (first + count).min(self.order.len());
        self.order
            .get(first.min(end)..end)
            .unwrap_or_default()
            .iter()
            .map(|&i| {
                self.columns
                    .iter()
                    .map(|&c| cell(c, &self.entries[i as usize]))
                    .collect()
            })
            .collect()
    }

    pub fn entry(&self, i: usize) -> Option<&Entry> {
        self.order.get(i).map(|&j| &self.entries[j as usize])
    }

    pub fn index_of(&self, path: &Path) -> Option<usize> {
        let &i = self.by_path.get(path)?;
        if !self.shown(i) {
            return None;
        }
        let at = self
            .order
            .partition_point(|&o| self.cmp(o, i) == Ordering::Less);
        self.order[at..]
            .iter()
            .position(|&o| o == i)
            .map(|k| at + k)
    }
}
