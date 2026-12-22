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
            (k, i) if k == "place" => self.side_rows().get(*i).map(|r| r.path.clone()),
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

    /// The sidebar's lines: places, and the subfolders of open ones.
    pub(super) fn side_rows(&self) -> Vec<crate::state::SideRow> {
        let paths: Vec<PathBuf> = self.places.iter().map(|p| p.path.clone()).collect();
        if self.flat_side {
            crate::state::SideTree::default().rows(&paths)
        } else {
            self.side.rows(&paths)
        }
    }

    /// The arrow of sidebar line `i`: list its subfolders under it, or hide them.
    pub(super) fn side_toggle(&mut self, i: usize) {
        let Some(path) = self.side_rows().get(i).map(|r| r.path.clone()) else {
            return;
        };
        if self.side.is_open(&path) {
            self.side.close(&path);
            self.refresh();
            return;
        }
        self.side.open(path.clone());
        let hidden = self.tab().view.show_hidden;
        std::thread::spawn(move || {
            let mut subs: Vec<PathBuf> = std::fs::read_dir(&path)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .filter(|e| hidden || !e.file_name().as_encoded_bytes().starts_with(b"."))
                        .map(|e| e.path())
                        .collect()
                })
                .unwrap_or_default();
            subs.sort_by_key(|p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase()
            });
            let _ = slint::invoke_from_event_loop(move || {
                with(|a| {
                    a.side.loaded(path, subs);
                    a.refresh();
                });
            });
        });
        self.refresh();
    }
}
