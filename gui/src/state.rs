//! One tab: where it is, where it has been, and the rows it shows. No UI here.
use files_app::engine::Event;
use files_app::rows::Rows;
use files_core::view::ViewConfig;
use std::path::PathBuf;

pub struct TabState {
    pub back: Vec<PathBuf>,
    pub fwd: Vec<PathBuf>,
    pub cur: PathBuf,
    pub generation: u64,
    pub rows: Rows,
    pub view: ViewConfig,
    /// First row on screen.
    pub first: usize,
    pub selected: Option<usize>,
    /// What is selected, by path: indexes move when the folder changes.
    pub selected_path: Option<PathBuf>,
    pub error: Option<String>,
}

impl TabState {
    pub fn new(cur: PathBuf) -> TabState {
        let view = ViewConfig::default();
        TabState {
            back: vec![],
            fwd: vec![],
            cur,
            generation: 0,
            rows: Rows::new(&view),
            view,
            first: 0,
            selected: None,
            selected_path: None,
            error: None,
        }
    }

    pub fn navigate(&mut self, to: PathBuf) {
        if to == self.cur {
            return;
        }
        self.back.push(std::mem::replace(&mut self.cur, to));
        self.fwd.clear();
    }

    pub fn go_back(&mut self) -> Option<PathBuf> {
        let to = self.back.pop()?;
        self.fwd.push(std::mem::replace(&mut self.cur, to.clone()));
        Some(to)
    }

    pub fn go_forward(&mut self) -> Option<PathBuf> {
        let to = self.fwd.pop()?;
        self.back.push(std::mem::replace(&mut self.cur, to.clone()));
        Some(to)
    }

    pub fn select(&mut self, i: usize) {
        self.selected = Some(i);
        self.selected_path = self.rows.entry(i).map(|e| e.path.clone());
    }

    pub fn selected_entry(&self) -> Option<&files_core::entry::Entry> {
        self.selected.and_then(|i| self.rows.entry(i))
    }

    fn reselect(&mut self) {
        self.selected = self
            .selected_path
            .as_deref()
            .and_then(|p| self.rows.index_of(p));
    }

    /// The view after a click on visible column `i`: same column flips the direction.
    pub fn sort_by_visible_column(&self, i: usize) -> ViewConfig {
        let mut v = self.view.clone();
        let Some(id) = v.columns.iter().filter(|c| c.visible).nth(i).map(|c| c.id) else {
            return v;
        };
        if v.sort.col == id {
            v.sort.desc = !v.sort.desc;
        } else {
            v.sort.col = id;
            v.sort.desc = false;
        }
        v
    }

    pub fn set_view(&mut self, v: ViewConfig) {
        self.rows.set_view(&v);
        self.view = v;
        self.reselect();
    }

    /// Applies an engine event; false when it was stale or changed nothing on screen.
    pub fn apply(&mut self, ev: Event) -> bool {
        match ev {
            Event::DirStarted {
                generation,
                path,
                view,
                ..
            } if generation > self.generation => {
                self.generation = generation;
                self.cur = path;
                self.rows = Rows::new(&view);
                self.view = view;
                self.first = 0;
                self.selected = None;
                self.selected_path = None;
                self.error = None;
                true
            }
            Event::Batch {
                generation,
                entries,
                ..
            } if generation == self.generation => {
                self.rows.extend(entries);
                self.reselect();
                true
            }
            Event::Changed {
                generation,
                upsert,
                removed,
                ..
            } if generation == self.generation => {
                self.rows.apply(upsert, &removed);
                self.reselect();
                true
            }
            Event::Relisted {
                generation,
                entries,
                ..
            } if generation == self.generation => {
                self.rows.replace(entries);
                self.reselect();
                true
            }
            Event::DirError {
                generation,
                message,
                ..
            } if generation == self.generation => {
                self.error = Some(message);
                true
            }
            Event::DirGone { generation, .. } if generation == self.generation => {
                self.error = Some("This folder was removed or moved. Press ↑ to go up.".into());
                true
            }
            Event::DirDone { generation, .. } => generation == self.generation,
            _ => false,
        }
    }
}

/// Case-insensitive subsequence match, for the palette.
pub fn fuzzy(query: &str, text: &str) -> bool {
    let mut t = text.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_whitespace())
        .all(|q| t.any(|c| c == q))
}

const ALL: [files_core::columns::ColumnId; 12] = {
    use files_core::columns::ColumnId::*;
    [
        Name,
        Size,
        Modified,
        Mime,
        Created,
        Accessed,
        Permissions,
        Owner,
        Group,
        Extension,
        DeepSize,
        Items,
    ]
};

/// Every column in the view's order, the ones not in the view appended hidden.
pub fn all_columns(v: &ViewConfig) -> Vec<files_core::view::ColumnSpec> {
    let mut out = v.columns.clone();
    for id in ALL {
        if !out.iter().any(|c| c.id == id) {
            out.push(files_core::view::ColumnSpec {
                id,
                width: 120,
                visible: false,
            });
        }
    }
    out
}

pub fn toggle_column(v: &ViewConfig, i: usize) -> ViewConfig {
    let mut cols = all_columns(v);
    if let Some(c) = cols.get_mut(i)
        && c.id != files_core::columns::ColumnId::Name
    {
        c.visible = !c.visible;
    }
    ViewConfig {
        columns: cols,
        ..v.clone()
    }
}

pub fn move_column(v: &ViewConfig, i: usize, delta: i32) -> ViewConfig {
    let mut cols = all_columns(v);
    let j = i as i64 + delta as i64;
    if i < cols.len() && j >= 0 && (j as usize) < cols.len() {
        cols.swap(i, j as usize);
    }
    ViewConfig {
        columns: cols,
        ..v.clone()
    }
}
