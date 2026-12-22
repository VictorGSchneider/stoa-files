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
    /// Ctrl/Shift-click marks, by path; empty means "just the cursor".
    pub marked: std::collections::HashSet<PathBuf>,
    /// Where a Shift-click range starts.
    pub anchor: usize,
    pub error: Option<String>,
    /// Columns view: the folders opened to the right of this one.
    pub children: Vec<Column>,
    /// The column with the keyboard: 0 is this tab's own folder.
    pub focus: usize,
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
        self.children
            .iter_mut()
            .find(|c| c.id == id)
            .map(|c| &mut c.tab)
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
        self.children.drain(..).map(|c| c.id).collect()
    }

    /// The deepest folder open: what the path bar shows in the columns view.
    pub fn deepest(&self) -> &std::path::Path {
        self.children.last().map_or(&self.cur, |c| &c.tab.cur)
    }

    pub fn select(&mut self, i: usize) {
        self.marked.clear();
        self.anchor = i;
        self.put_cursor(i);
    }

    pub fn put_cursor(&mut self, i: usize) {
        self.selected = Some(i);
        self.selected_path = self.rows.entry(i).map(|e| e.path.clone());
    }

    /// Keeps the first row on screen inside the list after it shrank
    /// (dotfiles hidden, files deleted): the last page stays full.
    pub fn clamp_first(&mut self, capacity: usize, per_row: usize) {
        let per = per_row.max(1);
        let last_page = self.rows.len().saturating_sub(capacity.max(1));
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
        if let Some(p) = self.rows.entry(i).map(|e| e.path.clone())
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
            .filter_map(|k| self.rows.entry(k).map(|e| e.path.clone()))
            .collect();
        self.put_cursor(i);
    }

    pub fn mark_all(&mut self) {
        self.marked = (0..self.rows.len())
            .filter_map(|k| self.rows.entry(k).map(|e| e.path.clone()))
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
            .filter_map(|p| Some((self.rows.index_of(p)?, p.clone())))
            .collect();
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    }

    pub fn selected_entry(&self) -> Option<&files_core::entry::Entry> {
        self.selected.and_then(|i| self.rows.entry(i))
    }

    /// Selects `path`, now or as soon as the folder lists it (after a rename).
    pub fn select_path(&mut self, path: PathBuf) {
        self.selected_path = Some(path);
        self.reselect();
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
    let mut v = n as f64;
    if n < 1024 {
        return format!("{n}B");
    }
    for unit in ["K", "M", "G", "T"] {
        v /= 1024.0;
        if v < 1024.0 || unit == "T" {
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
            let label = a.file_name().map_or_else(|| a.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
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
    let vis: Vec<usize> = (0..out.columns.len()).filter(|&k| out.columns[k].visible).collect();
    let Some(&src) = vis.get(from) else { return out };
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
    let vis: Vec<usize> = (0..out.columns.len()).filter(|&k| out.columns[k].visible).collect();
    let to = if to > from { to - 1 } else { to };
    let at = vis.get(to).copied().unwrap_or(out.columns.len());
    out.columns.insert(at, col);
    out
}
