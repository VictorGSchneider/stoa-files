//! Connects the window to the Engine. Engine events are forwarded to the UI
//! thread; the tabs live in a thread-local there, so nothing needs locking.
use crate::state::TabState;
use crate::state::{all_columns, fuzzy, middle, move_column, short_size, tag, toggle_column};
use crate::{AppWindow, ColumnChoice, ColumnHeader, Drag, MCol, MRow, PlaceItem, Row, TabInfo};
use files_app::engine::{Command, Engine, Event, TabId};
use files_core::columns::ColumnId;
use files_core::config::{Config, state_dir};
use files_core::places::{Place, PlaceKind, places};
use files_core::view::ViewMode;
use files_core::view::ViewStore;
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone)]
enum Action {
    Go(PathBuf),
    Tab(usize),
    Hidden,
    Mode(ViewMode),
    Column(usize),
    Apply,
    Terminal,
    CopyPath,
    NewTab,
}

struct App {
    ui: slint::Weak<AppWindow>,
    engine: Rc<Engine>,
    tabs: Vec<(TabId, TabState)>,
    current: usize,
    next_id: TabId,
    capacity: usize,
    per_row: usize,
    status: String,
    places: Vec<Place>,
    palette: Vec<(String, Action)>,
    /// Keyboard moves in the columns view open the next column after 110 ms.
    debounce: slint::Timer,
    pending: u64,
    /// The right-hand panel; a RefCell so `refresh` can follow the cursor.
    panel: RefCell<crate::panel::Panel>,
    /// What `:undo` can take back, newest last.
    undo: Vec<crate::command::Undo>,
    ops: files_ops::Queue,
    clip: Option<crate::clip::Clip>,
    /// The running job: id, verb, item count.
    job: Option<(files_ops::JobId, &'static str, usize)>,
    /// Open with: the apps on offer and the file.
    ow: (Vec<files_core::apps::App>, PathBuf),
    /// The folder a sidebar or path bar menu acts on.
    target: PathBuf,
    /// Drag and drop inside the window: what is dragged, and where it would land.
    dragged: Vec<PathBuf>,
    drop_row: Option<usize>,
    drop_other: Option<(String, usize)>,
    /// Opens a path bar folder when a drag rests on it.
    spring: slint::Timer,
    /// The sidebar tree: open folders, the lines on screen, and whether it is off.
    side: crate::state::SideTree,
    flat_side: bool,
    /// Folders visited, for the palette and the path bar.
    hist: Option<files_core::history::History>,
    /// Where each folder was left.
    spots: Option<files_core::spots::Spots>,
    /// Folder sizes, to drop the ones the app's own changes make wrong.
    sizes: Option<files_core::sizes::SizeCache>,
    /// Paths queued jobs change, dropped from the sizes when a job ends.
    touched: Vec<PathBuf>,
}

mod drag;
mod ops;

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

/// A panel job finished.
fn deliver(generation: u64, done: crate::panel::Done) {
    with(|a| {
        let ran = matches!(done, crate::panel::Done::Ran(_));
        let shown = a.panel.borrow_mut().accept(generation, done);
        if ran {
            a.panel.borrow_mut().reload();
        }
        if shown || ran {
            a.refresh();
        }
    });
}

thread_local! { static LATER: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) }; }

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let r = APP.with(|a| a.borrow_mut().as_mut().map(f));
    // UI functions can fire callbacks that need the App again: they run
    // only after the borrow above is released.
    loop {
        let next = LATER.with(|l| l.borrow_mut().drain(..).collect::<Vec<_>>());
        if next.is_empty() {
            break r;
        }
        next.into_iter().for_each(|f| f());
    }
}

/// Runs `f` on the window once the App is no longer borrowed.
fn later(ui: &AppWindow, f: impl FnOnce(&AppWindow) + 'static) {
    let w = ui.as_weak();
    LATER.with(|l| {
        l.borrow_mut().push(Box::new(move || {
            if let Some(ui) = w.upgrade() {
                f(&ui)
            }
        }))
    });
}

pub fn title(id: ColumnId) -> &'static str {
    match id {
        ColumnId::Name => "Name",
        ColumnId::Size => "Size",
        ColumnId::Modified => "Modified",
        ColumnId::Created => "Created",
        ColumnId::Accessed => "Accessed",
        ColumnId::Permissions => "Permissions",
        ColumnId::Owner => "Owner",
        ColumnId::Group => "Group",
        ColumnId::Mime => "Type",
        ColumnId::Extension => "Extension",
        ColumnId::DeepSize => "Total size",
        ColumnId::Items => "Items",
    }
}

/// Starts the engine and wires `ui`; `start` is the first tab's folder.
pub fn setup(ui: &AppWindow, start: PathBuf) {
    let cfg = Config::load();
    ops::show_settings(ui, &cfg);
    let store = ViewStore::open(&state_dir().join("views.db")).expect("view store");
    let (engine, events) = Engine::start(store, cfg);
    let (queue, op_events) = files_ops::Queue::start();
    std::thread::spawn(move || {
        for ev in op_events {
            let _ = slint::invoke_from_event_loop(move || {
                with(|app| app.op_event(ev));
            });
        }
    });
    ui.set_can_paste(true);
    let app = App {
        ui: ui.as_weak(),
        engine: Rc::new(engine),
        tabs: vec![],
        current: 0,
        next_id: 1,
        capacity: 30,
        per_row: 1,
        status: String::new(),
        places: places(),
        palette: vec![],
        debounce: slint::Timer::default(),
        pending: 0,
        panel: RefCell::default(),
        undo: vec![],
        ops: queue,
        clip: None,
        job: None,
        ow: (vec![], PathBuf::new()),
        target: PathBuf::new(),
        dragged: vec![],
        drop_row: None,
        drop_other: None,
        spring: slint::Timer::default(),
        side: Default::default(),
        flat_side: files_core::config::Config::load().flat_sidebar,
        hist: files_core::history::History::open(&state_dir().join("views.db")).ok(),
        spots: files_core::spots::Spots::open(&state_dir().join("views.db")).ok(),
        sizes: files_core::sizes::SizeCache::open(&state_dir().join("views.db")).ok(),
        touched: vec![],
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    std::thread::spawn(move || {
        for ev in events {
            let _ = slint::invoke_from_event_loop(move || {
                with(|app| app.event(ev));
            });
        }
    });
    with(|app| app.new_tab(start));
    ui.on_back(|| {
        with(|a| a.history(true));
    });
    ui.on_forward(|| {
        with(|a| a.history(false));
    });
    ui.on_up(|| {
        with(App::up);
    });
    ui.on_go(|s| {
        with(|a| a.go_typed(&s));
    });
    ui.on_go_place(|i| {
        with(|a| {
            if let Some(p) = a.places.get(i as usize).map(|p| p.path.clone()) {
                a.go(p)
            }
        });
    });
    ui.on_resize_done(|| {
        with(|a| {
            let (path, view) = (a.tab().cur.clone(), a.tab().view.clone());
            a.engine.send(Command::SetView { path, view });
        });
    });
    ui.on_new_tab(|| {
        with(|a| {
            let p = a.tab().cur.clone();
            a.new_tab(p)
        });
    });
    ui.on_close_tab(|i| {
        with(|a| a.close_tab(i as usize));
    });
    ui.on_switch_tab(|i| {
        with(|a| {
            a.current = (i as usize).min(a.tabs.len() - 1);
            a.refresh();
        });
    });
    ui.on_scrolled(|n| {
        with(|a| a.scroll_to(n.max(0) as usize));
    });
    ui.on_select(|n, ctrl, shift| {
        with(|a| {
            let (t, i) = (a.tab_mut(), n as usize);
            if ctrl {
                t.toggle_mark(i);
            } else if shift {
                t.extend_to(i);
            } else if t.is_marked(i) {
                t.put_cursor(i); // a click on the selection keeps it, for the menu
            } else {
                t.select(i);
            }
            a.refresh();
        });
    });
    ui.on_activate(|n| {
        with(|a| a.activate(n as usize));
    });
    ui.on_sort(|i| {
        with(|a| {
            let v = a.tab().sort_by_visible_column(i as usize);
            a.set_view(v)
        });
    });
    ui.on_resize_column(|i, w| {
        with(|a| a.resize(i as usize, w as u32));
    });
    ui.on_capacity_changed(|n| {
        with(|a| {
            a.capacity = n.max(1) as usize;
            a.per_row =
                a.ui.upgrade()
                    .map_or(1, |u| u.get_per_row().max(1) as usize);
            a.refresh();
        });
    });
    ui.on_key(|text, ctrl, alt, shift| {
        with(|a| a.key(&text, ctrl, alt, shift));
    });
    ui.on_cmd_edited(|s| {
        with(|a| {
            if let Some(ui) = a.ui.upgrade() {
                let kv: Vec<crate::KV> = crate::command::suggest(&s)
                    .into_iter()
                    .map(|(k, v)| crate::KV {
                        k: k.into(),
                        v: v.into(),
                    })
                    .collect();
                ui.set_cmd_suggest(ModelRc::new(VecModel::from(kv)));
                ui.set_cmd_error("".into());
            }
        });
    });
    ui.on_cmd_run(|s| {
        with(|a| a.command(&s));
    });
    ui.on_conflict_answer(|c, all| {
        with(|a| a.conflict_answer(c, all));
    });
    ui.on_setting(|k, v| {
        with(|a| a.setting(&k, &v));
    });
    ui.on_go_crumb(|i| {
        with(|a| {
            let t = a.tab();
            let shown = if t.view.mode == ViewMode::Columns {
                t.deepest()
            } else {
                &t.cur
            }
            .to_path_buf();
            if let Some((_, p)) = crate::state::crumbs(&shown).into_iter().nth(i as usize) {
                a.go(p);
            }
        });
    });
    ui.on_drop_column(|i, x| {
        with(|a| {
            let v = crate::state::drop_column(&a.tab().view, i as usize, x);
            a.set_view(v)
        });
    });
    ui.on_toggle(|i| {
        with(|a| a.toggle_tree(i as usize));
    });
    ui.on_target_place(|i| {
        with(|a| {
            if let Some(r) = a.side_rows().get(i as usize).cloned() {
                a.target = r.path;
                let bm = r
                    .place
                    .is_some_and(|k| a.places[k].kind == PlaceKind::Bookmark);
                if let Some(ui) = a.ui.upgrade() {
                    ui.set_target_bookmark(bm);
                }
            }
        });
    });
    ui.on_target_crumb(|i| {
        with(|a| {
            let t = a.tab();
            let shown = if t.view.mode == ViewMode::Columns {
                t.deepest()
            } else {
                &t.cur
            }
            .to_path_buf();
            if let Some((_, p)) = crate::state::crumbs(&shown).into_iter().nth(i as usize) {
                a.target = p;
            }
            if let Some(ui) = a.ui.upgrade() {
                ui.set_target_bookmark(false);
            }
        });
    });
    ui.on_drag_start(|i| {
        with(|a| a.drag_start(i as usize));
    });
    ui.on_drag_drop(|c, s| {
        with(|a| a.drag_drop(c, s));
    });
    ui.global::<Drag>().on_enter(|k, i| {
        with(|a| a.drag_enter(k.to_string(), i as usize));
    });
    ui.global::<Drag>().on_leave(|k, i| {
        with(|a| a.drag_leave(k.to_string(), i as usize));
    });
    ui.on_side_go(|i| {
        with(|a| {
            if let Some(p) = a.side_rows().get(i as usize).map(|r| r.path.clone()) {
                a.go(p);
            }
        });
    });
    ui.on_side_toggle(|i| {
        with(|a| a.side_toggle(i as usize));
    });
    ui.on_path_typed(|text| {
        with(|a| {
            let text = text.to_string();
            let mut out: Vec<PathBuf> = match &a.hist {
                Some(h) => h.top(
                    &text,
                    if text.is_empty() { 6 } else { 4 },
                    files_core::history::now(),
                ),
                None => vec![],
            };
            for p in crate::state::complete_dirs(&text) {
                if out.len() >= 8 {
                    break;
                }
                if !out.contains(&p) {
                    out.push(p);
                }
            }
            if let Some(ui) = a.ui.upgrade() {
                let v: Vec<SharedString> = out
                    .iter()
                    .map(|p| p.to_string_lossy().as_ref().into())
                    .collect();
                ui.set_path_suggest(ModelRc::new(VecModel::from(v)));
            }
        });
    });
    ui.on_op_cancel(|| {
        with(|a| a.op_cancel());
    });
    ui.on_ow_run(|i| {
        with(|a| a.ow_run(i as usize));
    });
    ui.on_menu(|s| {
        with(|a| a.menu(&s));
    });
    ui.on_panel_toggle(|| {
        with(|a| a.toggle_panel());
    });
    ui.on_panel_action(|s| {
        with(|a| a.panel_action(&s));
    });
    ui.on_panel_tile(|i| {
        with(|a| a.panel_tile(i as usize));
    });
    ui.on_panel_undo(|id| {
        with(|a| a.panel.borrow_mut().undo(id.to_string(), deliver));
    });
    ui.on_m_select(|k, i| {
        with(|a| a.m_cursor(k as usize, i as usize, false));
    });
    ui.on_m_activate(|k, i| {
        with(|a| a.m_activate(k as usize, i as usize));
    });
    ui.on_m_scrolled(|k, n| {
        with(|a| a.m_scroll(k as usize, n.max(0) as usize));
    });
    ui.on_set_mode(|m| {
        with(|a| {
            let mut v = a.tab().view.clone();
            v.mode = [
                ViewMode::List,
                ViewMode::Icons,
                ViewMode::Compact,
                ViewMode::Columns,
            ][m.clamp(0, 3) as usize];
            a.set_view(v)
        });
    });
    ui.on_toggle_column(|i| {
        with(|a| {
            let v = toggle_column(&a.tab().view, i as usize);
            a.set_view(v)
        });
    });
    ui.on_move_column(|i, d| {
        with(|a| {
            let v = move_column(&a.tab().view, i as usize, d);
            a.set_view(v)
        });
    });
    ui.on_palette_query(|q| {
        with(|a| a.palette_query(&q));
    });
    ui.on_palette_run(|i| {
        with(|a| a.palette_run(i as usize));
    });
}

/// Updates a model in place. Replacing it would destroy and recreate every
/// element, which loses hover, presses and double-clicks in progress.
fn sync<T: Clone + PartialEq + 'static>(
    model: ModelRc<T>,
    set: impl FnOnce(ModelRc<T>),
    new: Vec<T>,
) {
    use slint::Model;
    let Some(vm) = model.as_any().downcast_ref::<VecModel<T>>() else {
        set(ModelRc::new(VecModel::from(new)));
        return;
    };
    let n = vm.row_count();
    for (i, item) in new.iter().enumerate() {
        if i >= n {
            vm.push(item.clone());
        } else if vm.row_data(i).as_ref() != Some(item) {
            vm.set_row_data(i, item.clone());
        }
    }
    for i in (new.len()..n).rev() {
        vm.remove(i);
    }
}

impl App {
    fn tab(&self) -> &TabState {
        &self.tabs[self.current].1
    }
    /// The list the keyboard is in: the focused column in the columns view.
    fn focused_col_mut(&mut self) -> &mut TabState {
        let t = self.tab_mut();
        if t.view.mode == ViewMode::Columns {
            let f = t.focus;
            t.col_mut(f)
        } else {
            t
        }
    }

    fn tab_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.current].1
    }
    fn id(&self) -> TabId {
        self.tabs[self.current].0
    }

    fn new_tab(&mut self, path: PathBuf) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push((id, TabState::new(path.clone())));
        self.visit(&path);
        self.current = self.tabs.len() - 1;
        self.engine.send(Command::OpenDir { tab: id, path });
        self.refresh();
    }

    fn close_tab(&mut self, i: usize) {
        if self.tabs.len() == 1 || i >= self.tabs.len() {
            return;
        }
        self.save_spot(i);
        let (id, mut t) = self.tabs.remove(i);
        for c in t.reset_columns().into_iter().chain([id]) {
            self.engine.send(Command::CloseTab { tab: c });
        }
        self.current = self.current.min(self.tabs.len() - 1);
        self.refresh();
    }

    /// A folder's arrow in the list: expand it in place, or collapse it.
    fn toggle_tree(&mut self, i: usize) {
        let Some((e, _)) = self.tab().at(i) else {
            return;
        };
        if !e.is_dir() {
            return;
        }
        let path = e.path.clone();
        if self.tab().is_expanded(&path) {
            for id in self.tab_mut().collapse(&path) {
                self.engine.send(Command::CloseTab { tab: id });
            }
        } else {
            let id = self.next_id;
            self.next_id += 1;
            self.tab_mut().expand(id, path.clone());
            self.engine.send(Command::OpenDir { tab: id, path });
        }
        self.refresh();
    }

    /// Child columns go when the tab moves to another folder.
    fn close_columns(&mut self) {
        for id in self.tab_mut().reset_columns() {
            self.engine.send(Command::CloseTab { tab: id });
        }
    }

    fn go(&mut self, path: PathBuf) {
        self.save_spot(self.current);
        self.close_columns();
        let id = self.id();
        self.tab_mut().navigate(path.clone());
        self.visit(&path);
        self.engine.send(Command::OpenDir { tab: id, path });
    }

    /// The path bar: unchanged text keeps the real (maybe non-UTF-8) path.
    fn go_typed(&mut self, typed: &str) {
        let cur = self.tab().cur.clone();
        if typed == cur.to_string_lossy() {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        self.go(files_app::launch::expand_input(typed, &home, &cur));
    }

    fn history(&mut self, back: bool) {
        self.save_spot(self.current);
        self.close_columns();
        let id = self.id();
        let t = self.tab_mut();
        if let Some(p) = if back { t.go_back() } else { t.go_forward() } {
            self.visit(&p);
            self.engine.send(Command::OpenDir { tab: id, path: p });
        }
    }

    fn up(&mut self) {
        if let Some(p) = self.tab().cur.parent().map(PathBuf::from) {
            self.go(p);
        }
    }

    fn activate(&mut self, i: usize) {
        let Some(e) = self.tab().at(i).map(|x| x.0) else {
            return;
        };
        let (path, dir) = (e.path.clone(), e.is_dir());
        if dir {
            self.go(path)
        } else {
            self.engine.send(Command::Open { path })
        }
    }

    /// The cursor lands on row `i` of column `k`. A click opens the folder
    /// at once; the keyboard waits 110 ms so fast moves do not list every folder.
    fn m_cursor(&mut self, k: usize, i: usize, wait: bool) {
        let m = self.tab_mut().cursor(k, i);
        for id in m.closed {
            self.engine.send(Command::CloseTab { tab: id });
        }
        self.pending += 1;
        if let Some(path) = m.open {
            if wait {
                let token = self.pending;
                self.debounce.start(
                    slint::TimerMode::SingleShot,
                    std::time::Duration::from_millis(110),
                    move || {
                        with(|a| {
                            if a.pending == token {
                                a.open_column(path.clone());
                            }
                        });
                    },
                );
            } else {
                self.open_column(path);
            }
        }
        self.keep_visible();
        self.refresh();
    }

    fn save_spot(&self, i: usize) {
        if let (Some(s), Some((_, t))) = (&self.spots, self.tabs.get(i))
            && t.error.is_none()
        {
            s.save(&t.cur, &t.spot());
        }
    }

    /// A folder finished listing: put it back the way it was left.
    fn restore_spot(&mut self, i: usize) {
        let Some(spot) = self.spots.as_ref().and_then(|s| s.get(&self.tabs[i].1.cur)) else {
            return;
        };
        let (cap, per) = (self.capacity, self.per_row);
        let t = &mut self.tabs[i].1;
        if t.selected.is_none()
            && let Some(p) = spot.selected
        {
            t.select_path(p);
        }
        t.first = spot.first;
        t.clamp_first(cap, per);
        let cur = t.cur.clone();
        for p in spot.open {
            if p.starts_with(&cur) && p.is_dir() && !self.tabs[i].1.is_expanded(&p) {
                let id = self.next_id;
                self.next_id += 1;
                self.tabs[i].1.expand(id, p.clone());
                self.engine.send(Command::OpenDir { tab: id, path: p });
            }
        }
    }

    fn visit(&self, p: &std::path::Path) {
        if let Some(h) = &self.hist {
            h.visit(p, files_core::history::now());
        }
    }

    fn open_column(&mut self, path: PathBuf) {
        let id = self.next_id;
        self.next_id += 1;
        self.tab_mut().open_child(id, path.clone());
        self.visit(&path);
        self.engine.send(Command::OpenDir { tab: id, path });
        self.refresh();
    }

    /// Double-click or Enter: into a folder, or open a file.
    fn m_activate(&mut self, k: usize, i: usize) {
        let Some(e) = self
            .tab()
            .col(k.min(self.tab().children.len()))
            .rows
            .entry(i)
        else {
            return;
        };
        let (path, dir) = (e.path.clone(), e.is_dir());
        if dir {
            let open = self.tab().children.get(k).is_none_or(|c| c.tab.cur != path);
            if open {
                self.m_cursor(k, i, false);
            }
            self.tab_mut().enter();
            self.refresh();
        } else {
            self.engine.send(Command::Open { path });
        }
    }

    fn m_scroll(&mut self, k: usize, first: usize) {
        let cap = self.capacity;
        if k > self.tab().children.len() {
            return;
        }
        let c = self.tab_mut().col_mut(k);
        c.first = first.min(c.rows.len().saturating_sub(cap));
        self.refresh();
    }

    /// Keeps the focused column's selection on screen.
    fn keep_visible(&mut self) {
        let cap = self.capacity.max(1);
        let f = self.tab().focus;
        let c = self.tab_mut().col_mut(f);
        if let Some(s) = c.selected {
            if s < c.first {
                c.first = s;
            } else if s >= c.first + cap {
                c.first = s + 1 - cap;
            }
        }
    }

    /// Arrow keys in the columns view. Returns false for keys it does not take.
    fn m_key(&mut self, is: &dyn Fn(Key) -> bool, text: &str) -> bool {
        let f = self.tab().focus;
        let col = self.tab().col(f);
        let (n, sel) = (col.rows.len(), col.selected);
        if is(Key::UpArrow) || text == "k" || is(Key::DownArrow) || text == "j" {
            if n == 0 {
                return true;
            }
            let down = is(Key::DownArrow) || text == "j";
            let s = match sel {
                None => 0,
                Some(s) if down => (s + 1).min(n - 1),
                Some(s) => s.saturating_sub(1),
            };
            self.m_cursor(f, s, true);
        } else if is(Key::RightArrow) || text == "l" {
            if self.tab_mut().enter() {
                self.keep_visible();
                let f = self.tab().focus;
                if let Some(s) = self.tab().col(f).selected {
                    self.m_cursor(f, s, true);
                }
                self.refresh();
            }
        } else if is(Key::LeftArrow) || text == "h" {
            if self.tab_mut().leave() {
                self.refresh();
            } else {
                self.up();
            }
        } else if is(Key::Return) {
            if let Some(s) = sel {
                self.m_activate(f, s);
            }
        } else {
            return false;
        }
        true
    }

    fn set_view(&mut self, v: files_core::view::ViewConfig) {
        let (cap, per) = (self.capacity, self.per_row);
        self.tab_mut().set_view(v.clone());
        self.tab_mut().clamp_first(cap, per);
        let path = self.tab().cur.clone();
        self.engine.send(Command::SetView { path, view: v });
        self.refresh();
    }

    /// While dragging: local only (no re-sort, no write); saved on release.
    fn resize(&mut self, visible_i: usize, w: u32) {
        let mut v = self.tab().view.clone();
        if let Some(c) = v.columns.iter_mut().filter(|c| c.visible).nth(visible_i) {
            c.width = w.max(40);
        }
        self.tab_mut().set_view(v);
        self.refresh();
    }

    fn scroll_to(&mut self, first: usize) {
        let cap = self.capacity;
        let per = self.per_row.max(1);
        let t = self.tab_mut();
        let max_first = t.len().saturating_sub(cap).div_ceil(per) * per;
        t.first = (first.min(max_first) / per) * per;
        self.refresh();
    }

    fn palette_query(&mut self, q: &str) {
        let mut all: Vec<(String, Action)> = vec![];
        for p in &self.places {
            all.push((format!("Go to {}", p.name), Action::Go(p.path.clone())));
        }
        if let Some(h) = &self.hist {
            for p in h.top("", 30, files_core::history::now()) {
                if !self.places.iter().any(|x| x.path == p) {
                    all.push((format!("Go to {}", p.to_string_lossy()), Action::Go(p)));
                }
            }
        }
        for (i, (_, t)) in self.tabs.iter().enumerate() {
            all.push((format!("Tab: {}", t.cur.to_string_lossy()), Action::Tab(i)));
        }
        all.push(("Show or hide hidden files".into(), Action::Hidden));
        all.push(("View: list".into(), Action::Mode(ViewMode::List)));
        all.push(("View: icons".into(), Action::Mode(ViewMode::Icons)));
        all.push(("View: compact".into(), Action::Mode(ViewMode::Compact)));
        all.push(("View: columns".into(), Action::Mode(ViewMode::Columns)));
        for (i, c) in all_columns(&self.tab().view).iter().enumerate().skip(1) {
            all.push((
                format!(
                    "Column: {} ({})",
                    title(c.id),
                    if c.visible { "hide" } else { "show" }
                ),
                Action::Column(i),
            ));
        }
        all.push(("Apply this view to subfolders".into(), Action::Apply));
        all.push(("Open terminal here".into(), Action::Terminal));
        all.push(("Copy path".into(), Action::CopyPath));
        all.push(("New tab".into(), Action::NewTab));
        self.palette = all
            .into_iter()
            .filter(|(s, _)| fuzzy(q, s))
            .take(12)
            .collect();
        if let Some(ui) = self.ui.upgrade() {
            let items: Vec<SharedString> = self
                .palette
                .iter()
                .map(|(s, _)| s.as_str().into())
                .collect();
            sync(ui.get_palette_items(), |m| ui.set_palette_items(m), items);
        }
    }

    fn palette_run(&mut self, i: usize) {
        let Some((_, action)) = self.palette.get(i).cloned() else {
            return;
        };
        if let Some(ui) = self.ui.upgrade() {
            later(&ui, |ui| ui.invoke_close_overlays());
        }
        let id = self.id();
        match action {
            Action::Go(p) => self.go(p),
            Action::Tab(i) => {
                self.current = i.min(self.tabs.len() - 1);
                self.refresh();
            }
            Action::Hidden => {
                self.toggle_hidden();
            }
            Action::Mode(m) => {
                let mut v = self.tab().view.clone();
                v.mode = m;
                self.set_view(v);
            }
            Action::Column(c) => {
                let v = toggle_column(&self.tab().view, c);
                self.set_view(v);
            }
            Action::Apply => self.engine.send(Command::ApplyToSubfolders { tab: id }),
            Action::Terminal => self.engine.send(Command::OpenTerminal {
                dir: self.tab().cur.clone(),
            }),
            Action::CopyPath => {
                let mut c = std::process::Command::new("wl-copy");
                c.arg(&self.tab().cur);
                let ok = files_app::launch::spawn(c).is_ok();
                self.status = if ok {
                    "Path copied".into()
                } else {
                    "Could not copy: wl-copy is missing".into()
                };
                self.refresh();
            }
            Action::NewTab => {
                let p = self.tab().cur.clone();
                self.new_tab(p);
            }
        }
    }

    fn select_move(&mut self, delta: isize) {
        let cap = self.capacity;
        let t = self.tab_mut();
        if t.is_empty() {
            return;
        }
        let last = t.len() - 1;
        let cur = t.selected.map_or(0, |s| s as isize + delta);
        let s = cur.clamp(0, last as isize) as usize;
        t.select(s);
        if s < t.first {
            t.first = s;
        }
        if s >= t.first + cap {
            t.first = s + 1 - cap;
        }
        let per = self.per_row.max(1);
        let t = self.tab_mut();
        t.first = (t.first / per) * per;
        self.refresh();
    }

    fn key(&mut self, text: &str, ctrl: bool, alt: bool, shift: bool) {
        let is = |k: Key| text == SharedString::from(k).as_str();
        let page = self.capacity as isize;
        let plain = !ctrl && !alt;
        if self.tab().view.mode == ViewMode::Columns && !ctrl && !alt && self.m_key(&is, text) {
            return;
        }
        if text == "i" && !ctrl && !alt {
            self.toggle_panel();
            return;
        }
        if !ctrl && !alt && (text == ":" || text == "?" || text == " ") {
            if let Some(ui) = self.ui.upgrade() {
                match text {
                    ":" => later(&ui, |ui| ui.invoke_open_cmd("".into(), -1)),
                    "?" => ui.set_keys_open(!ui.get_keys_open()),
                    _ if ui.get_ql_open() => ui.set_ql_open(false),
                    _ => self.quick_look(),
                }
            }
            return;
        }
        if ctrl && shift && !alt && text.eq_ignore_ascii_case("n") {
            let name = crate::state::new_folder_name(&self.shown_folder());
            let name = name
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if let Some(ui) = self.ui.upgrade() {
                later(&ui, move |ui| {
                    ui.invoke_open_cmd(format!("mkdir {name}").into(), 6)
                });
            }
            return;
        }
        if ctrl && !alt {
            let done = match text.to_ascii_lowercase().as_str() {
                "a" if self.tab().view.mode != ViewMode::Columns => {
                    self.tab_mut().mark_all();
                    true
                }
                "c" => {
                    self.copy_files(false);
                    true
                }
                "x" => {
                    self.copy_files(true);
                    true
                }
                "v" => {
                    self.paste();
                    true
                }
                "z" => {
                    if let Err(e) = self.undo_last() {
                        self.status = e;
                    }
                    true
                }
                _ => false,
            };
            if done {
                return self.refresh();
            }
        }
        if !ctrl && !alt && is(Key::Delete) {
            self.trash_selection();
            return self.refresh();
        }
        if !ctrl && !alt && is(Key::F2) {
            let name = self
                .targets()
                .first()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            if let (Some(n), Some(ui)) = (name, self.ui.upgrade()) {
                later(&ui, move |ui| {
                    ui.invoke_open_cmd(format!("mv {n}").into(), 3)
                });
            }
            return;
        }
        if alt && is(Key::LeftArrow) {
            self.history(true);
        } else if alt && is(Key::RightArrow) {
            self.history(false);
        } else if (alt && is(Key::UpArrow)) || is(Key::Backspace) {
            self.up();
        } else if is(Key::Escape) {
            self.focused_col_mut().clear_marks();
            self.refresh();
            if let Some(ui) = self.ui.upgrade() {
                later(&ui, |ui| ui.invoke_close_overlays());
            }
        } else if ctrl && text.eq_ignore_ascii_case("k") {
            if let Some(ui) = self.ui.upgrade() {
                later(&ui, |ui| ui.invoke_open_palette());
            }
        } else if is(Key::UpArrow) || (plain && text == "k") {
            self.select_move(-(self.per_row as isize));
        } else if is(Key::DownArrow) || (plain && text == "j") {
            self.select_move(self.per_row as isize);
        } else if is(Key::RightArrow) && self.per_row == 1 && self.tab().view.mode == ViewMode::List
        {
            if let Some(i) = self.tab().selected
                && self
                    .tab()
                    .at(i)
                    .is_some_and(|(e, _)| e.is_dir() && !self.tab().is_expanded(&e.path))
            {
                self.toggle_tree(i);
            }
        } else if is(Key::LeftArrow) && self.per_row == 1 && self.tab().view.mode == ViewMode::List
        {
            let Some(i) = self.tab().selected else { return };
            let Some((e, _)) = self.tab().at(i) else {
                return;
            };
            let p = e.path.clone();
            let target = if self.tab().is_expanded(&p) {
                Some(p)
            } else {
                p.parent()
                    .filter(|q| self.tab().is_expanded(q))
                    .map(PathBuf::from)
            };
            if let Some(dir) = target {
                for id in self.tab_mut().collapse(&dir) {
                    self.engine.send(Command::CloseTab { tab: id });
                }
                self.tab_mut().select_path(dir);
                self.refresh();
            }
        } else if (is(Key::LeftArrow) || (plain && text == "h")) && self.per_row > 1 {
            self.select_move(-1);
        } else if (is(Key::RightArrow) || (plain && text == "l")) && self.per_row > 1 {
            self.select_move(1);
        } else if is(Key::PageUp) {
            self.select_move(-page);
        } else if is(Key::PageDown) {
            self.select_move(page);
        } else if is(Key::Home) {
            self.select_move(isize::MIN / 2);
        } else if is(Key::End) {
            self.select_move(isize::MAX / 2);
        } else if is(Key::Return) {
            if let Some(s) = self.tab().selected {
                self.activate(s);
            }
        } else if ctrl && text.eq_ignore_ascii_case("t") {
            let p = self.tab().cur.clone();
            self.new_tab(p);
        } else if ctrl && text.eq_ignore_ascii_case("w") {
            self.close_tab(self.current);
        } else if ctrl && text.eq_ignore_ascii_case("l") {
            if let Some(ui) = self.ui.upgrade() {
                later(&ui, |ui| ui.invoke_edit_path());
            }
        } else if ctrl && text.eq_ignore_ascii_case("h") {
            self.toggle_hidden();
        } else if ctrl && text == "'" {
            self.engine.send(Command::OpenTerminal {
                dir: self.tab().cur.clone(),
            });
        }
    }

    /// The folder on screen: the focused column in the columns view.
    fn shown_folder(&self) -> PathBuf {
        let t = self.tab();
        if t.view.mode == ViewMode::Columns {
            t.col(t.focus).cur.clone()
        } else {
            t.cur.clone()
        }
    }

    fn menu(&mut self, action: &str) {
        use files_core::columns::ColumnId;
        match action {
            "open" | "term" | "copy" => self.panel_action(action),
            "t-open" => self.go(self.target.clone()),
            "t-tab" => self.new_tab(self.target.clone()),
            "t-term" => self.engine.send(Command::OpenTerminal {
                dir: self.target.clone(),
            }),
            "t-copy" => {
                let mut c = std::process::Command::new("wl-copy");
                c.arg(&self.target);
                self.status = if files_app::launch::spawn(c).is_ok() {
                    "Path copied".into()
                } else {
                    "wl-copy is not installed".into()
                };
            }
            "t-unbookmark" => {
                self.status = match files_core::places::unbookmark(&self.target) {
                    Ok(()) => "Removed from bookmarks".into(),
                    Err(e) => format!("Could not change the bookmarks: {e}"),
                };
                self.places = places();
            }
            "mkdir" => {
                let p = crate::state::new_folder_name(&self.shown_folder());
                self.forget_sizes(std::slice::from_ref(&p));
                self.status = match std::fs::create_dir(&p) {
                    Ok(()) => format!(
                        "Made {}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    Err(e) => format!("Could not make the folder: {e}"),
                };
            }
            "tab" => self.new_tab(self.shown_folder()),
            "measure" => {
                if !self.panel.borrow().open {
                    self.toggle_panel();
                }
                self.panel_action("measure");
            }
            "trash" => self.trash_selection(),
            "cut" => self.copy_files(true),
            "copy-files" => self.copy_files(false),
            "paste" => self.paste(),
            "open-with" => self.open_with(),
            "close-tab" => self.close_tab(self.current),
            "undo" => {
                if let Err(e) = self.undo_last() {
                    self.status = e;
                }
            }
            "select-all" => self.key("a", true, false, false),
            "rename" => self.key(&SharedString::from(Key::F2), false, false, false),
            "home" => self.go(PathBuf::from(std::env::var_os("HOME").unwrap_or_default())),
            "hidden" => {
                self.toggle_hidden();
            }
            s if s.starts_with("sort-") => {
                let col = match s {
                    "sort-size" => ColumnId::Size,
                    "sort-date" => ColumnId::Modified,
                    "sort-kind" => ColumnId::Mime,
                    _ => ColumnId::Name,
                };
                let v = crate::state::sorted_by(&self.tab().view, col);
                self.set_view(v);
            }
            _ => {}
        }
        self.refresh();
    }

    /// A line typed after `:`. Errors keep the line open with the message.
    fn command(&mut self, line: &str) {
        use crate::command::{self as c, Cmd, Undo};
        let Some(ui) = self.ui.upgrade() else { return };
        // Commands make, touch or rename things in the folder shown.
        self.forget_sizes(&[self.shown_folder()]);
        let sel = {
            let t = self.tab();
            let col = if t.view.mode == ViewMode::Columns {
                t.col(t.focus)
            } else {
                t
            };
            col.selected_entry().map(|e| e.path.clone())
        };
        let here = self.shown_folder();
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let need = |s: &Option<PathBuf>| {
            s.clone()
                .ok_or_else(|| "select something first".to_string())
        };
        let r: Result<String, String> = (|| match c::parse(line)? {
            Cmd::Cd(p) => {
                self.go(files_app::launch::expand_input(&p, &home, &here));
                Ok(String::new())
            }
            Cmd::Mkdir(n) => c::make_dir(&here, &n)
                .map(|p| {
                    self.undo.push(Undo::Created(p));
                    format!("Made {n}")
                })
                .map_err(|e| e.to_string()),
            Cmd::Touch(n) => c::touch(&here, &n)
                .map(|p| {
                    self.undo.push(Undo::Created(p));
                    format!("Made {n}")
                })
                .map_err(|e| e.to_string()),
            Cmd::Mv(n) => {
                let from = need(&sel)?;
                c::rename(&from, &n)
                    .map(|to| {
                        self.focused_col_mut().select_path(to.clone());
                        self.undo.push(Undo::Renamed { from, to });
                        format!("Renamed to {n}")
                    })
                    .map_err(|e| e.to_string())
            }
            Cmd::Cp(n) => {
                let from = need(&sel)?;
                c::duplicate(&from, &n)
                    .map(|p| {
                        self.undo.push(Undo::Created(p));
                        format!("Copied to {n}")
                    })
                    .map_err(|e| e.to_string())
            }
            Cmd::Rm => {
                need(&sel)?;
                self.menu("trash");
                Ok(String::new())
            }
            Cmd::Open => {
                self.panel_action("open");
                Ok(String::new())
            }
            Cmd::Sort(col) => {
                let v = crate::state::sorted_by(&self.tab().view, col);
                self.set_view(v);
                Ok(String::new())
            }
            Cmd::Hidden => {
                self.menu("hidden");
                Ok(String::new())
            }
            Cmd::Du => {
                self.menu("measure");
                Ok(String::new())
            }
            Cmd::Term => {
                self.panel_action("term");
                Ok(String::new())
            }
            Cmd::Tab(p) => {
                let to = p.map_or(here.clone(), |p| {
                    files_app::launch::expand_input(&p, &home, &here)
                });
                self.new_tab(to);
                Ok(String::new())
            }
            Cmd::Undo => self.undo_last(),
            Cmd::Sha(expected) => {
                let f = need(&sel)?;
                std::thread::spawn(move || {
                    let msg = match files_core::inspect::sums(&f, &|| false) {
                        Ok(s) => {
                            let sha = s
                                .iter()
                                .find(|x| x.0 == "SHA-256")
                                .map(|x| x.1.clone())
                                .unwrap_or_default();
                            match expected {
                                Some(e) if e.eq_ignore_ascii_case(&sha) => {
                                    format!("SHA-256 matches: {sha}")
                                }
                                Some(_) => format!("SHA-256 does NOT match: {sha}"),
                                None => format!("SHA-256 {sha}"),
                            }
                        }
                        Err(e) => format!("sha: {e}"),
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        with(|a| {
                            a.status = msg;
                            a.refresh();
                        })
                        .unwrap_or(())
                    });
                });
                Ok("Computing SHA-256…".into())
            }
        })();
        match r {
            Ok(msg) => {
                if !msg.is_empty() {
                    self.status = msg;
                }
                later(&ui, |ui| ui.invoke_close_overlays());
            }
            Err(e) => ui.set_cmd_error(e.into()),
        }
        self.refresh();
    }

    /// Space: an `ls -l` of a folder, or the first look at a file.
    fn quick_look(&mut self) {
        let Some(e) = self.panel_entry().0 else {
            return;
        };
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_ql_title(e.display_name().into());
        ui.set_ql_sub("…".into());
        ui.set_ql_lines(ModelRc::default());
        ui.set_ql_has_picture(false);
        ui.set_ql_open(true);
        let path = e.path.clone();
        std::thread::spawn(move || {
            let picture = crate::state::preview(&path, 732, 470);
            let (sub, lines) = match &picture {
                Some(_) => {
                    let (w, h) = image::image_dimensions(&path).unwrap_or((0, 0));
                    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                    (
                        format!("image · {w}×{h} · {}", crate::state::short_size(size)),
                        vec![],
                    )
                }
                None => crate::state::quick_look(&path),
            };
            let _ = slint::invoke_from_event_loop(move || {
                with(|a| {
                    if let Some(ui) = a.ui.upgrade().filter(|u| u.get_ql_open()) {
                        ui.set_ql_sub(sub.into());
                        ui.set_ql_lines(ModelRc::new(VecModel::from(
                            lines
                                .into_iter()
                                .map(SharedString::from)
                                .collect::<Vec<_>>(),
                        )));
                        if let Some((w, h, px)) = picture {
                            let buf =
                                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                                    &px, w, h,
                                );
                            ui.set_ql_picture(slint::Image::from_rgba8(buf));
                            ui.set_ql_has_picture(true);
                        }
                    }
                })
                .unwrap_or(())
            });
        });
    }

    fn toggle_panel(&mut self) {
        let open = !self.panel.borrow().open;
        self.panel.borrow_mut().open = open;
        if !open {
            self.panel.borrow_mut().retarget(None, deliver);
        }
        self.refresh();
    }

    /// What the panel describes: the entry under the cursor, else the folder.
    fn panel_entry(&self) -> (Option<files_core::entry::Entry>, Option<usize>) {
        let t = self.tab();
        let c = if t.view.mode == ViewMode::Columns {
            t.col(t.focus)
        } else {
            t
        };
        match c.selected_entry() {
            Some(e) => {
                let count = t
                    .children
                    .iter()
                    .find(|k| k.tab.cur == e.path)
                    .map(|k| k.tab.rows.len());
                (Some(e.clone()), count)
            }
            None => (
                Some(files_core::entry::Entry::from_path(&c.cur)),
                Some(c.rows.len()),
            ),
        }
    }

    fn panel_action(&mut self, a: &str) {
        let Some(e) = self.panel_entry().0 else {
            return;
        };
        match a {
            "open" if e.is_dir() => self.go(e.path.clone()),
            "open" => self.engine.send(Command::Open {
                path: e.path.clone(),
            }),
            "copy" => {
                let mut c = std::process::Command::new("wl-copy");
                c.arg(&e.path);
                self.status = if files_app::launch::spawn(c).is_ok() {
                    "Path copied".into()
                } else {
                    "wl-copy is not installed".into()
                };
            }
            "term" => {
                let dir = if e.is_dir() {
                    e.path.clone()
                } else {
                    e.path.parent().map(PathBuf::from).unwrap_or_default()
                };
                self.engine.send(Command::OpenTerminal { dir });
            }
            "sums" => self.panel.borrow_mut().checksums(deliver),
            "measure" => self.panel.borrow_mut().measure(deliver),
            "stop" => self.panel.borrow_mut().stop(),
            "sift" => self.panel.borrow_mut().run_sift(deliver),
            _ => {}
        }
        self.refresh();
    }

    /// A block of the space map: a folder opens.
    fn panel_tile(&mut self, i: usize) {
        let Some(path) = self.panel_entry().0.map(|e| e.path) else {
            return;
        };
        let child = {
            let p = self.panel.borrow();
            let Some(n) = p.node_for(&path) else { return };
            let (w, h) = crate::panel_view::MAP;
            crate::inspector::tiles(n, w, h, 14)
                .get(i)
                .and_then(|t| t.child)
                .and_then(|c| n.children.get(c))
                .filter(|c| c.is_dir)
                .map(|c| c.path.clone())
        };
        if let Some(p) = child {
            self.go(p);
            self.refresh();
        }
    }

    fn miller_cols(&self, width: f32) -> Vec<MCol> {
        let t = self.tab();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        // Room for the name: column minus tag, size and padding; ~8.6 px a character.
        let chars = (((width - 113.0) / 8.6).floor() as usize).max(6);
        (0..=t.children.len())
            .map(|k| {
                let c = t.col(k);
                let title = if home.as_deref() == Some(c.cur.as_path()) {
                    "~".to_string()
                } else {
                    c.cur.file_name().map_or_else(
                        || c.cur.to_string_lossy().into_owned(),
                        |n| n.to_string_lossy().into_owned(),
                    )
                };
                let end = (c.first + self.capacity).min(c.rows.len());
                let rows: Vec<MRow> = (c.first..end)
                    .filter_map(|i| c.rows.entry(i).map(|e| (i, e)))
                    .map(|(i, e)| {
                        let name = e.display_name();
                        let name = if e.is_dir() {
                            format!("{}/", middle(&name, chars.saturating_sub(1)))
                        } else {
                            middle(&name, chars)
                        };
                        MRow {
                            tag: tag(e).into(),
                            name: name.into(),
                            size: if e.is_dir() {
                                SharedString::new()
                            } else {
                                short_size(e.size).into()
                            },
                            is_dir: e.is_dir(),
                            selected: c.selected == Some(i),
                        }
                    })
                    .collect();
                MCol {
                    title: title.into(),
                    count: c.rows.len().to_string().into(),
                    rows: ModelRc::new(VecModel::from(rows)),
                    total: c.rows.len() as i32,
                    first: c.first as i32,
                    focused: k == t.focus,
                }
            })
            .collect()
    }

    fn event(&mut self, ev: Event) {
        if let Event::Notice(m) = &ev {
            self.status = m.clone();
            self.refresh();
            return;
        }
        let tab = match &ev {
            Event::DirStarted { tab, .. }
            | Event::Batch { tab, .. }
            | Event::DirDone { tab, .. }
            | Event::DirError { tab, .. }
            | Event::Changed { tab, .. }
            | Event::DirGone { tab, .. }
            | Event::Relisted { tab, .. } => *tab,
            _ => return,
        };
        let (cur, cap, per) = (self.current, self.capacity, self.per_row);
        let done_top = match &ev {
            Event::DirDone { tab, generation } => self
                .tabs
                .iter()
                .position(|(id, t)| id == tab && *generation == t.generation),
            _ => None,
        };
        let found = self.tabs.iter_mut().enumerate().find_map(|(i, (id, t))| {
            let target = if *id == tab {
                Some(t)
            } else {
                t.child_mut(tab)
            };
            target.map(|x| (i, x))
        });
        if let Some((i, target)) = found
            && target.apply(ev)
            && {
                target.clamp_first(cap, per);
                i == cur
            }
        {
            if let Some(k) = done_top {
                self.restore_spot(k);
            }
            self.refresh();
        } else if let Some(k) = done_top {
            self.restore_spot(k);
        }
    }

    fn refresh(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let t = self.tab();
        let tabs: Vec<TabInfo> = self
            .tabs
            .iter()
            .map(|(_, s)| TabInfo {
                title: s
                    .cur
                    .file_name()
                    .map_or_else(|| s.cur.to_string_lossy(), |n| n.to_string_lossy())
                    .as_ref()
                    .into(),
            })
            .collect();
        sync(ui.get_tabs(), |m| ui.set_tabs(m), tabs);
        ui.set_current_tab(self.current as i32);
        let columns_view = t.view.mode == ViewMode::Columns;
        let shown = if columns_view { t.deepest() } else { &t.cur };
        ui.set_path(shown.to_string_lossy().as_ref().into());
        let labels: Vec<SharedString> = crate::state::crumbs(shown)
            .into_iter()
            .map(|c| c.0.into())
            .collect();
        sync(ui.get_crumbs(), |m| ui.set_crumbs(m), labels);
        if columns_view {
            sync(
                ui.get_mcols(),
                |m| ui.set_mcols(m),
                self.miller_cols(ui.get_m_col_width()),
            );
        }
        let c = if columns_view { t.col(t.focus) } else { t };
        ui.set_menu_sel(c.selected.is_some());
        ui.set_menu_hidden(t.view.show_hidden);
        ui.set_menu_sort(
            match t.view.sort.col {
                ColumnId::Size => "size",
                ColumnId::Modified => "date",
                ColumnId::Mime => "kind",
                ColumnId::Name => "name",
                _ => "",
            }
            .into(),
        );
        let open = self.panel.borrow().open;
        ui.set_panel_open(open);
        if open {
            let (e, count) = self.panel_entry();
            self.panel
                .borrow_mut()
                .retarget(e.as_ref().map(|e| e.path.clone()), deliver);
            ui.set_panel(crate::panel_view::data(
                &self.panel.borrow(),
                e.as_ref(),
                count,
            ));
        }
        ui.set_can_back(!t.back.is_empty());
        ui.set_can_forward(!t.fwd.is_empty());
        let cols: Vec<ColumnHeader> = t
            .view
            .columns
            .iter()
            .filter(|c| c.visible)
            .map(|c| ColumnHeader {
                title: title(c.id).into(),
                width: c.width as f32,
                sorted: t.view.sort.col == c.id,
                desc: t.view.sort.desc,
            })
            .collect();
        sync(ui.get_columns(), |m| ui.set_columns(m), cols);
        let rows: Vec<Row> = t
            .window(t.first, self.capacity)
            .into_iter()
            .enumerate()
            .map(|(k, (cells, depth, e))| {
                let i = t.first + k;
                Row {
                    cells: ModelRc::new(VecModel::from(
                        cells
                            .into_iter()
                            .map(SharedString::from)
                            .collect::<Vec<_>>(),
                    )),
                    is_dir: e.is_dir(),
                    selected: t.selected == Some(i) || t.is_marked(i),
                    depth: depth as i32,
                    expanded: e.is_dir() && t.is_expanded(&e.path),
                }
            })
            .collect();
        let mut rows = rows;
        // A drag that opened another folder keeps its row alive until the drop.
        if !self.dragged.is_empty() {
            let had = slint::Model::row_count(&ui.get_rows());
            rows.resize_with(rows.len().max(had), Row::default);
        }
        sync(ui.get_rows(), |m| ui.set_rows(m), rows);
        ui.set_total(t.len() as i32);
        let vis: Vec<_> = t.view.columns.iter().filter(|c| c.visible).collect();
        let name_col = vis.iter().position(|c| c.id == ColumnId::Name);
        let name_x: u32 = vis
            .iter()
            .take(name_col.unwrap_or(0))
            .map(|c| c.width)
            .sum();
        ui.set_name_col(name_col.map_or(-1, |k| k as i32));
        ui.set_name_x(8.0 + name_x as f32);
        ui.set_first(t.first as i32);
        let status = match &t.error {
            Some(e) => e.clone(),
            None if !self.status.is_empty() => self.status.clone(),
            None => format!("{} items", t.rows.len()),
        };
        ui.set_status(status.into());
        ui.set_mode(match t.view.mode {
            ViewMode::List => 0,
            ViewMode::Icons => 1,
            ViewMode::Compact => 2,
            ViewMode::Columns => 3,
        });
        let icon = |k: PlaceKind| match k {
            PlaceKind::Home => "⌂",
            PlaceKind::XdgDir => "▸",
            PlaceKind::Bookmark => "★",
            PlaceKind::Mount => "⛁",
            PlaceKind::Trash => "♲",
        };
        let places: Vec<PlaceItem> = self
            .places
            .iter()
            .map(|p| PlaceItem {
                name: p.name.as_str().into(),
                path: p.path.to_string_lossy().as_ref().into(),
                icon: icon(p.kind).into(),
                current: p.path == t.cur,
                depth: 0,
                expandable: false,
                expanded: false,
            })
            .collect();
        sync(ui.get_places(), |m| ui.set_places(m), places);
        let side: Vec<PlaceItem> = self
            .side_rows()
            .iter()
            .map(|r| {
                let place = r.place.map(|k| &self.places[k]);
                PlaceItem {
                    name: place
                        .map_or_else(
                            || {
                                r.path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned()
                            },
                            |p| p.name.clone(),
                        )
                        .into(),
                    path: r.path.to_string_lossy().as_ref().into(),
                    icon: place.map_or("", |p| icon(p.kind)).into(),
                    current: r.path == t.cur,
                    depth: r.depth as i32,
                    expandable: !self.flat_side && place.is_none_or(|p| p.kind != PlaceKind::Trash),
                    expanded: self.side.is_open(&r.path),
                }
            })
            .collect();
        sync(ui.get_side_items(), |m| ui.set_side_items(m), side);
        let choices: Vec<ColumnChoice> = all_columns(&t.view)
            .iter()
            .map(|c| ColumnChoice {
                title: title(c.id).into(),
                visible: c.visible,
            })
            .collect();
        sync(
            ui.get_column_choices(),
            |m| ui.set_column_choices(m),
            choices,
        );
    }
}
