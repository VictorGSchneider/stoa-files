//! One tab: where it is, where it has been, and the rows it shows. No UI here.
use files_app::engine::Event;
use files_app::rows::Rows;
use files_core::view::ViewConfig;
use std::path::{Path, PathBuf};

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
    /// Ctrl/Shift-click marks, by path; empty means "just the cursor".
    pub marked: std::collections::HashSet<PathBuf>,
    /// Where a Shift-click range starts.
    pub anchor: usize,
    pub error: Option<String>,
    /// Columns view: the folders opened to the right of this one.
    pub children: Vec<Column>,
    /// The column with the keyboard: 0 is this tab's own folder.
    pub focus: usize,
    /// List view: folders expanded in place, each with its own listing.
    pub open: Vec<Branch>,
}

pub struct Branch {
    pub id: files_app::engine::TabId,
    pub tab: TabState,
}

pub struct Column {
    pub id: files_app::engine::TabId,
    pub tab: TabState,
}

/// What a cursor move in the columns view asks of the engine.
#[derive(Debug, Default, PartialEq)]
pub struct CursorMove {
    pub closed: Vec<files_app::engine::TabId>,
    pub open: Option<PathBuf>,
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
            marked: Default::default(),
            anchor: 0,
            error: None,
            children: vec![],
            focus: 0,
            open: vec![],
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

    pub fn col(&self, k: usize) -> &TabState {
        if k == 0 {
            self
        } else {
            &self.children[k - 1].tab
        }
    }

    pub fn col_mut(&mut self, k: usize) -> &mut TabState {
        if k == 0 {
            self
        } else {
            &mut self.children[k - 1].tab
        }
    }

    pub fn child_mut(&mut self, id: files_app::engine::TabId) -> Option<&mut TabState> {
        if let Some(k) = self.children.iter().position(|c| c.id == id) {
            return Some(&mut self.children[k].tab);
        }
        self.branch_mut(id)
    }

    /// The cursor lands on row `i` of column `k`: the columns after it close,
    /// and a folder asks to be opened next to it.
    pub fn cursor(&mut self, k: usize, i: usize) -> CursorMove {
        let k = k.min(self.children.len());
        self.focus = k;
        let col = self.col_mut(k);
        col.select(i);
        let open = col
            .selected_entry()
            .filter(|e| e.is_dir())
            .map(|e| e.path.clone());
        let closed = self.children.drain(k..).map(|c| c.id).collect();
        CursorMove { closed, open }
    }

    pub fn open_child(&mut self, id: files_app::engine::TabId, path: PathBuf) {
        self.children.push(Column {
            id,
            tab: TabState::new(path),
        });
    }

    /// Focus moves into the column on the right, if there is one.
    pub fn enter(&mut self) -> bool {
        if self.focus < self.children.len() {
            self.focus += 1;
            if self.col(self.focus).selected.is_none() && !self.col(self.focus).rows.is_empty() {
                self.col_mut(self.focus).select(0);
            }
            true
        } else {
            false
        }
    }

    pub fn leave(&mut self) -> bool {
        let moved = self.focus > 0;
        self.focus = self.focus.saturating_sub(1);
        moved
    }

    /// A new folder: every child column goes.
    pub fn reset_columns(&mut self) -> Vec<files_app::engine::TabId> {
        self.focus = 0;
        let mut ids: Vec<_> = self.children.drain(..).map(|c| c.id).collect();
        ids.extend(self.open.drain(..).map(|b| b.id));
        ids
    }

    /// The deepest folder open: what the path bar shows in the columns view.
    pub fn deepest(&self) -> &std::path::Path {
        self.children.last().map_or(&self.cur, |c| &c.tab.cur)
    }

    /// Rows on screen in order: (0 = own rows, k = branch k-1, row, depth).
    fn flat(&self) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::with_capacity(self.rows.len());
        self.level(0, 0, &mut out);
        out
    }

    fn level(&self, owner: usize, depth: usize, out: &mut Vec<(usize, usize, usize)>) {
        let rows = if owner == 0 {
            &self.rows
        } else {
            &self.open[owner - 1].tab.rows
        };
        for r in 0..rows.len() {
            out.push((owner, r, depth));
            if let Some(e) = rows.entry(r).filter(|e| e.is_dir())
                && let Some(k) = self.open.iter().position(|b| b.tab.cur == e.path)
            {
                self.level(k + 1, depth + 1, out);
            }
        }
    }

    fn owner_rows(&self, owner: usize) -> &Rows {
        if owner == 0 {
            &self.rows
        } else {
            &self.open[owner - 1].tab.rows
        }
    }

    /// How many rows are on the list, expanded folders included.
    pub fn len(&self) -> usize {
        if self.open.is_empty() {
            self.rows.len()
        } else {
            self.flat().len()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Row `i` of the list and how deep it sits.
    pub fn at(&self, i: usize) -> Option<(&files_core::entry::Entry, usize)> {
        if self.open.is_empty() {
            return self.rows.entry(i).map(|e| (e, 0));
        }
        let (o, r, d) = *self.flat().get(i)?;
        self.owner_rows(o).entry(r).map(|e| (e, d))
    }

    fn at_entry(&self, i: usize) -> Option<&files_core::entry::Entry> {
        self.at(i).map(|x| x.0)
    }

    fn index_of(&self, p: &std::path::Path) -> Option<usize> {
        if self.open.is_empty() {
            return self.rows.index_of(p);
        }
        self.flat()
            .iter()
            .position(|&(o, r, _)| self.owner_rows(o).entry(r).is_some_and(|e| e.path == p))
    }

    /// Rows `first..first+count`: (cells, depth, entry).
    pub fn window(
        &self,
        first: usize,
        count: usize,
    ) -> Vec<(Vec<String>, usize, &files_core::entry::Entry)> {
        if self.open.is_empty() {
            return self
                .rows
                .window(first, count)
                .into_iter()
                .enumerate()
                .filter_map(|(k, c)| self.rows.entry(first + k).map(|e| (c, 0, e)))
                .collect();
        }
        let flat = self.flat();
        flat.iter()
            .skip(first)
            .take(count)
            .filter_map(|&(o, r, d)| {
                let rows = self.owner_rows(o);
                let c = rows.window(r, 1).into_iter().next()?;
                rows.entry(r).map(|e| (c, d, e))
            })
            .collect()
    }

    pub fn expand(&mut self, id: files_app::engine::TabId, path: PathBuf) {
        let mut tab = TabState::new(path);
        tab.view = self.view.clone();
        tab.rows = Rows::new(&self.view);
        self.open.push(Branch { id, tab });
    }

    pub fn is_expanded(&self, p: &std::path::Path) -> bool {
        self.open.iter().any(|b| b.tab.cur == p)
    }

    /// Closes `p` and everything expanded inside it; their listing ids.
    pub fn collapse(&mut self, p: &std::path::Path) -> Vec<files_app::engine::TabId> {
        let (gone, keep): (Vec<Branch>, Vec<Branch>) = std::mem::take(&mut self.open)
            .into_iter()
            .partition(|b| b.tab.cur.starts_with(p));
        self.open = keep;
        self.reselect();
        gone.into_iter().map(|b| b.id).collect()
    }

    pub fn branch_mut(&mut self, id: files_app::engine::TabId) -> Option<&mut TabState> {
        self.open
            .iter_mut()
            .find(|b| b.id == id)
            .map(|b| &mut b.tab)
    }

    pub fn select(&mut self, i: usize) {
        self.marked.clear();
        self.anchor = i;
        self.put_cursor(i);
    }

    pub fn put_cursor(&mut self, i: usize) {
        self.selected = Some(i);
        self.selected_path = self.at_entry(i).map(|e| e.path.clone());
    }

    /// Keeps the first row on screen inside the list after it shrank
    /// (dotfiles hidden, files deleted): the last page stays full.
    pub fn clamp_first(&mut self, capacity: usize, per_row: usize) {
        let per = per_row.max(1);
        let last_page = self.len().saturating_sub(capacity.max(1));
        let first = self.first.min(last_page.div_ceil(per) * per);
        self.first = first / per * per;
    }

    /// Ctrl-click: row `i` in or out of the selection; the cursor goes there.
    pub fn toggle_mark(&mut self, i: usize) {
        if self.marked.is_empty()
            && let Some(p) = self.selected_path.clone()
        {
            self.marked.insert(p);
        }
        if let Some(p) = self.at_entry(i).map(|e| e.path.clone())
            && !self.marked.remove(&p)
        {
            self.marked.insert(p);
        }
        self.anchor = i;
        self.put_cursor(i);
    }

    /// Shift-click: everything from the anchor to `i`.
    pub fn extend_to(&mut self, i: usize) {
        let (a, b) = (self.anchor.min(i), self.anchor.max(i));
        self.marked = (a..=b)
            .filter_map(|k| self.at_entry(k).map(|e| e.path.clone()))
            .collect();
        self.put_cursor(i);
    }

    pub fn mark_all(&mut self) {
        self.marked = (0..self.len())
            .filter_map(|k| self.at_entry(k).map(|e| e.path.clone()))
            .collect();
    }

    pub fn clear_marks(&mut self) {
        self.marked.clear();
    }

    pub fn is_marked(&self, i: usize) -> bool {
        self.rows
            .entry(i)
            .is_some_and(|e| self.marked.contains(&e.path))
    }

    /// What an operation acts on: the marked rows in screen order, else the cursor.
    pub fn targets(&self) -> Vec<PathBuf> {
        if self.marked.is_empty() {
            return self
                .selected_entry()
                .map(|e| e.path.clone())
                .into_iter()
                .collect();
        }
        let mut v: Vec<(usize, PathBuf)> = self
            .marked
            .iter()
            .filter_map(|p| Some((self.index_of(p)?, p.clone())))
            .collect();
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    }

    pub fn selected_entry(&self) -> Option<&files_core::entry::Entry> {
        self.selected.and_then(|i| self.at_entry(i))
    }

    /// Where this folder is being left: scroll, selection, expanded folders.
    pub fn spot(&self) -> files_core::spots::Spot {
        files_core::spots::Spot {
            first: self.first,
            selected: self
                .selected_entry()
                .map(|e| e.path.clone())
                .or_else(|| self.selected_path.clone()),
            open: self.open.iter().map(|b| b.tab.cur.clone()).collect(),
        }
    }

    /// Selects `path`, now or as soon as the folder lists it (after a rename).
    pub fn select_path(&mut self, path: PathBuf) {
        self.selected_path = Some(path);
        self.reselect();
    }

    fn reselect(&mut self) {
        self.selected = self.selected_path.as_deref().and_then(|p| self.index_of(p));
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
        for b in &mut self.open {
            b.tab.set_view(v.clone());
        }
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
                self.marked.clear();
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
                width: if id == files_core::columns::ColumnId::Permissions {
                    300
                } else {
                    120
                },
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

/// How many columns fit and how wide each is (Phosphor: about 228 px each).
pub fn columns_fit(avail: f32) -> (usize, f32) {
    let n = ((avail / 228.0).floor() as usize).max(1);
    (n, avail / n as f32)
}

/// `name` cut to `max` characters in the middle, keeping the end.
pub fn middle(name: &str, max: usize) -> String {
    let n = name.chars().count();
    if n <= max || max < 4 {
        return name.into();
    }
    let tail = (max / 2).min(12);
    let head = max - 1 - tail;
    let c: Vec<char> = name.chars().collect();
    c[..head]
        .iter()
        .chain(std::iter::once(&'…'))
        .chain(&c[n - tail..])
        .collect()
}

/// A three-letter kind, shown instead of an icon.
pub fn tag(e: &files_core::entry::Entry) -> &'static str {
    if e.is_dir() {
        return "dir";
    }
    let name = e
        .path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ext = name.rsplit_once('.').map_or("", |x| x.1);
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "heic" | "avif" | "tiff"
        | "ico" => "img",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" => "vid",
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => "aud",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "epub" | "xls" | "xlsx" | "ods" | "ppt"
        | "pptx" | "odp" => "doc",
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "iso" => "arc",
        "rs" | "py" | "c" | "h" | "cpp" | "js" | "ts" | "go" | "java" | "kt" | "dart" | "sh"
        | "zsh" | "lua" | "slint" | "lean" => "src",
        "txt" | "md" | "ini" | "conf" | "log" | "csv" => "txt",
        "json" | "toml" | "yaml" | "yml" | "xml" | "sqlite" | "db" => "dat",
        "pub" | "pem" | "key" | "crt" | "gpg" | "asc" => "key",
        "appimage" | "deb" | "rpm" | "exe" | "msi" | "flatpakref" => "app",
        _ => "bin",
    }
}

/// Sizes in four characters or so: "26B", "1.7K", "217K", "3.0M".
pub fn short_size(n: u64) -> String {
    let (k, _) = files_core::units::scale();
    let mut v = n as f64;
    if v < k {
        return format!("{n}B");
    }
    for unit in ["K", "M", "G", "T"] {
        v /= k;
        if v < k || unit == "T" {
            return if v < 10.0 {
                format!("{v:.1}{unit}")
            } else {
                format!("{v:.0}{unit}")
            };
        }
    }
    unreachable!()
}

/// "New folder", or "New folder 2" and so on when the name is taken.
pub fn new_folder_name(dir: &std::path::Path) -> PathBuf {
    std::iter::once("New folder".to_string())
        .chain((2..).map(|n| format!("New folder {n}")))
        .map(|n| dir.join(n))
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .expect("some number is free")
}

/// The view sorted by `col` from the menu: sizes and dates biggest/newest first.
pub fn sorted_by(v: &ViewConfig, col: files_core::columns::ColumnId) -> ViewConfig {
    use files_core::columns::ColumnId::*;
    let mut v = v.clone();
    v.sort.col = col;
    v.sort.desc = matches!(col, Size | Modified | Created | Accessed);
    v
}

/// Quick look: a folder as `ls -l` (folders first, up to 200), a file as its
/// first look. Returns (subtitle, lines). Reads the disk: call off the UI thread.
pub fn quick_look(path: &std::path::Path) -> (String, Vec<String>) {
    use files_core::columns::{ColumnId, cell};
    use files_core::entry::Entry;
    if path.is_dir() {
        let Ok(rd) = std::fs::read_dir(path) else {
            return ("cannot be read".into(), vec![]);
        };
        let mut es: Vec<Entry> = rd
            .flatten()
            .take(200)
            .map(|d| Entry::from_path(&d.path()))
            .collect();
        es.sort_by(|a, b| {
            b.is_dir().cmp(&a.is_dir()).then_with(|| {
                files_core::columns::natural_cmp(&a.display_name(), &b.display_name())
            })
        });
        let lines = es
            .iter()
            .map(|e| {
                let mode = crate::inspector::mode_string(e.mode);
                let size = if e.is_dir() {
                    "-".to_string()
                } else {
                    short_size(e.size)
                };
                let name = if e.is_dir() {
                    format!("{}/", e.display_name())
                } else {
                    e.display_name()
                };
                format!(
                    "{}  {:>6}  {}  {}",
                    &mode[..10],
                    size,
                    cell(ColumnId::Modified, e),
                    name
                )
            })
            .collect();
        return (format!("{} items", es.len()), lines);
    }
    match files_core::inspect::inspect_file(path) {
        Ok(r) => (
            format!(
                "{} · {}",
                if r.text { "text" } else { r.signature.as_str() },
                short_size(std::fs::metadata(path).map_or(0, |m| m.len()))
            ),
            r.look,
        ),
        Err(e) => (e.to_string(), vec![]),
    }
}

/// A PNG or JPEG scaled to fit `max_w`×`max_h` (never enlarged), as RGBA
/// bytes; None when it cannot be decoded. Call off the UI thread.
pub fn preview(path: &std::path::Path, max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let img = if img.width() > max_w || img.height() > max_h {
        img.thumbnail(max_w, max_h)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

/// The path bar's buttons: (label, folder) from the root down to `p`.
pub fn crumbs(p: &std::path::Path) -> Vec<(String, PathBuf)> {
    p.ancestors()
        .map(|a| {
            let label = a.file_name().map_or_else(
                || a.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            (label, a.to_path_buf())
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Visible column `from` dropped at `x` (header coordinates, after the 8 px
/// padding): it goes before the first column whose middle is right of `x`.
pub fn drop_column(v: &ViewConfig, from: usize, x: f32) -> ViewConfig {
    let mut out = v.clone();
    let vis: Vec<usize> = (0..out.columns.len())
        .filter(|&k| out.columns[k].visible)
        .collect();
    let Some(&src) = vis.get(from) else {
        return out;
    };
    let mut edge = 8.0;
    let mut to = vis.len();
    for (n, &k) in vis.iter().enumerate() {
        let w = out.columns[k].width as f32;
        if x < edge + w / 2.0 {
            to = n;
            break;
        }
        edge += w;
    }
    let col = out.columns.remove(src);
    // Where visible slot `to` now sits among all columns.
    let vis: Vec<usize> = (0..out.columns.len())
        .filter(|&k| out.columns[k].visible)
        .collect();
    let to = if to > from { to - 1 } else { to };
    let at = vis.get(to).copied().unwrap_or(out.columns.len());
    out.columns.insert(at, col);
    out
}

/// What dropping `sources` on `dest` does: Some(true) moves, Some(false)
/// copies, None does nothing. Same disk moves and another disk copies;
/// Ctrl forces a copy and Shift a move.
pub fn drop_kind(
    sources: &[PathBuf],
    dest: &Path,
    ctrl: bool,
    shift: bool,
    same_disk: bool,
) -> Option<bool> {
    if sources.is_empty() || sources.iter().any(|s| dest.starts_with(s)) {
        return None;
    }
    let mv = shift || (!ctrl && same_disk);
    if mv && sources.iter().all(|s| s.parent() == Some(dest)) {
        return None;
    }
    Some(mv)
}

/// The sidebar as a folder tree: which folders are open and their subfolders.
#[derive(Default)]
pub struct SideTree {
    open: std::collections::HashMap<PathBuf, Option<Vec<PathBuf>>>,
}

/// One sidebar line: a place (`place` is its index) or a folder inside one.
#[derive(Debug, Clone)]
pub struct SideRow {
    pub path: PathBuf,
    pub depth: usize,
    pub place: Option<usize>,
}

impl SideTree {
    /// Opens `p`; its subfolders come later through `loaded`.
    pub fn open(&mut self, p: PathBuf) {
        self.open.insert(p, None);
    }

    pub fn loaded(&mut self, p: PathBuf, subfolders: Vec<PathBuf>) {
        if let Some(slot) = self.open.get_mut(&p) {
            *slot = Some(subfolders);
        }
    }

    pub fn is_open(&self, p: &Path) -> bool {
        self.open.contains_key(p)
    }

    /// Closes `p` and everything open inside it.
    pub fn close(&mut self, p: &Path) {
        self.open.retain(|k, _| !k.starts_with(p));
    }

    pub fn rows(&self, places: &[PathBuf]) -> Vec<SideRow> {
        let mut out = vec![];
        for (i, p) in places.iter().enumerate() {
            out.push(SideRow {
                path: p.clone(),
                depth: 0,
                place: Some(i),
            });
            self.under(p, 1, &mut out);
        }
        out
    }

    fn under(&self, p: &Path, depth: usize, out: &mut Vec<SideRow>) {
        let Some(Some(subs)) = self.open.get(p) else {
            return;
        };
        for s in subs {
            out.push(SideRow {
                path: s.clone(),
                depth,
                place: None,
            });
            self.under(s, depth + 1, out);
        }
    }
}

/// Folders that complete a typed path: inside the typed parent, starting
/// with the last part (case ignored); dotfolders only when it starts with a dot.
pub fn complete_dirs(typed: &str) -> Vec<PathBuf> {
    let Some(cut) = typed.rfind('/') else {
        return vec![];
    };
    let (parent, part) = (&typed[..=cut], typed[cut + 1..].to_lowercase());
    let Ok(rd) = std::fs::read_dir(parent) else {
        return vec![];
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.starts_with(&part) && (part.starts_with('.') || !n.starts_with('.'))
        })
        .map(|e| e.path())
        .collect();
    out.sort_by_key(|p| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    });
    out
}

/// The paths a file job changes, so the folder sizes above them are dropped.
pub fn touched(job: &files_ops::Job) -> Vec<PathBuf> {
    use files_ops::Job;
    match job {
        Job::Copy { dest, .. } => vec![dest.clone()],
        Job::Move { sources, dest } => sources.iter().cloned().chain([dest.clone()]).collect(),
        Job::Trash(paths) => paths.clone(),
        Job::Undo(u) => u
            .made
            .iter()
            .cloned()
            .chain(u.moved.iter().flat_map(|(a, b)| [a.clone(), b.clone()]))
            .chain(u.trashed.iter().map(|(a, _)| a.clone()))
            .collect(),
    }
}
