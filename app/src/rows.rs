//! All entries of the open folder, and the order and filter the view asks
//! for. The UI only ever receives the rows on screen (`window`), because the
//! software renderer breaks on positions past ~32000 px.
use files_core::columns::{ColumnId, cell, compare};
use files_core::entry::Entry;
use files_core::view::ViewConfig;
use std::path::{Path, PathBuf};

pub struct Rows {
    entries: Vec<Entry>,
    order: Vec<u32>,
    view: ViewConfig,
    columns: Vec<ColumnId>,
}

impl Rows {
    pub fn new(view: &ViewConfig) -> Rows {
        let mut r = Rows {
            entries: vec![],
            order: vec![],
            view: view.clone(),
            columns: vec![],
        };
        r.set_view(view);
        r
    }

    fn shown(&self, e: &Entry) -> bool {
        self.view.show_hidden || !e.hidden
    }

    fn resort(&mut self) {
        let (entries, spec) = (&self.entries, &self.view.sort);
        // Already-sorted runs make this close to linear when a batch is appended.
        self.order
            .sort_by(|&a, &b| compare(spec, &entries[a as usize], &entries[b as usize]));
    }

    /// Sorts only the batch, then merges it in: b·log n comparisons instead of
    /// re-sorting n entries for every batch of a large folder.
    pub fn extend(&mut self, batch: Vec<Entry>) {
        let start = self.entries.len() as u32;
        self.entries.extend(batch);
        let (entries, spec) = (&self.entries, &self.view.sort);
        let cmp = |a: u32, b: u32| compare(spec, &entries[a as usize], &entries[b as usize]);
        let mut new: Vec<u32> = (start..entries.len() as u32)
            .filter(|&i| self.view.show_hidden || !entries[i as usize].hidden)
            .collect();
        new.sort_by(|&a, &b| cmp(a, b));
        let old = std::mem::take(&mut self.order);
        let mut merged = Vec::with_capacity(old.len() + new.len());
        let mut rest = &old[..];
        for n in new {
            let at = rest.partition_point(|&o| cmp(o, n) != std::cmp::Ordering::Greater);
            merged.extend_from_slice(&rest[..at]);
            merged.push(n);
            rest = &rest[at..];
        }
        merged.extend_from_slice(rest);
        self.order = merged;
    }

    pub fn apply(&mut self, upsert: Vec<Entry>, removed: &[PathBuf]) {
        let gone: std::collections::HashSet<&Path> = removed
            .iter()
            .map(PathBuf::as_path)
            .chain(upsert.iter().map(|e| e.path.as_path()))
            .collect();
        let mut kept: Vec<Entry> = std::mem::take(&mut self.entries)
            .into_iter()
            .filter(|e| !gone.contains(e.path.as_path()))
            .collect();
        kept.extend(upsert);
        self.entries = kept;
        self.refilter();
    }

    fn refilter(&mut self) {
        self.order = (0..self.entries.len() as u32)
            .filter(|&i| self.shown(&self.entries[i as usize]))
            .collect();
        self.resort();
    }

    pub fn set_view(&mut self, view: &ViewConfig) {
        self.view = view.clone();
        self.columns = view
            .columns
            .iter()
            .filter(|c| c.visible)
            .map(|c| c.id)
            .collect();
        self.refilter();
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
        self.order
            .iter()
            .position(|&j| self.entries[j as usize].path == path)
    }
}
