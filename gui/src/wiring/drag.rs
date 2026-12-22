//! Drag and drop inside the window: rows onto folders, places, path bar
//! buttons or the list itself. A path bar button opens its folder when a
//! drag rests on it, so items can be carried down into it.

use super::{App, with};
use crate::Drag;
use files_ops::Job;
use slint::ComponentHandle;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn same_disk(a: &Path, b: &Path) -> bool {
    match (std::fs::symlink_metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev(),
        _ => false,
    }
}

impl App {
    /// The folder of path bar button `i`.
    pub(super) fn crumb_path(&self, i: usize) -> Option<PathBuf> {
        let t = self.tab();
        let shown = if t.view.mode == files_core::view::ViewMode::Columns {
            t.deepest()
        } else {
            &t.cur
        };
        crate::state::crumbs(shown).into_iter().nth(i).map(|x| x.1)
    }

    pub(super) fn drag_start(&mut self, i: usize) {
        let t = self.tab();
        if t.selected != Some(i) && !t.is_marked(i) {
            self.tab_mut().select(i);
        }
        self.dragged = self.targets();
        let label = match self.dragged.as_slice() {
            [one] => one
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            many => format!("{} items", many.len()),
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Drag>().set_label(label.into());
        }
        self.refresh();
    }

    pub(super) fn drag_enter(&mut self, kind: String, i: usize) {
        if kind == "row" {
            self.drop_row = Some(i);
            return;
        }
        if kind == "crumb" {
            self.spring.start(
                slint::TimerMode::SingleShot,
                Duration::from_millis(700),
                move || {
                    with(|a| {
                        if a.drop_other
                            .as_ref()
                            .is_some_and(|(k, n)| k == "crumb" && *n == i)
                            && let Some(p) = a.crumb_path(i)
                            && p != a.shown_folder()
                        {
                            a.go(p);
                        }
                    });
                },
            );
        }
        self.drop_other = Some((kind, i));
    }

    pub(super) fn drag_leave(&mut self, kind: String, i: usize) {
        if kind == "row" {
            if self.drop_row == Some(i) {
                self.drop_row = None;
            }
        } else if self
            .drop_other
            .as_ref()
            .is_some_and(|(k, n)| *k == kind && *n == i)
        {
            self.drop_other = None;
            self.spring.stop();
        }
    }

    /// Where the drag would land now.
    fn drop_dest(&self) -> Option<PathBuf> {
        if let Some(e) = self
            .drop_row
            .and_then(|i| self.tab().at(i))
            .map(|x| x.0)
            .filter(|e| e.is_dir())
        {
            return Some(e.path.clone());
        }
        match self.drop_other.as_ref()? {
            (k, i) if k == "place" => self.places.get(*i).map(|p| p.path.clone()),
            (k, i) if k == "crumb" => self.crumb_path(*i),
            _ => Some(self.shown_folder()),
        }
    }

    pub(super) fn drag_drop(&mut self, ctrl: bool, shift: bool) {
        self.spring.stop();
        let sources = std::mem::take(&mut self.dragged);
        let dest = self.drop_dest();
        (self.drop_row, self.drop_other) = (None, None);
        let Some(dest) = dest else {
            self.refresh();
            return;
        };
        let same = sources.first().is_some_and(|s| same_disk(s, &dest));
        match crate::state::drop_kind(&sources, &dest, ctrl, shift, same) {
            Some(true) => {
                self.ops.push(Job::Move { sources, dest });
            }
            Some(false) => {
                self.ops.push(Job::Copy { sources, dest });
            }
            None => {}
        }
        self.refresh();
    }
}
