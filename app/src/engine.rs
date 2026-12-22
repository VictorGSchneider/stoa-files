//! The Engine owns the slow work. The UI sends Commands and receives Events;
//! every listing carries a generation so the UI can drop stale ones.
use files_core::config::Config;
use files_core::entry::Entry;
use files_core::listing::read_dir;
use files_core::view::{ViewConfig, ViewStore};
use inotify::{EventMask, Inotify, WatchMask};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type TabId = u32;
const BATCH: usize = 500;

pub enum Command {
    OpenDir {
        tab: TabId,
        path: PathBuf,
    },
    Refresh {
        tab: TabId,
    },
    CloseTab {
        tab: TabId,
    },
    /// The view of `path`: the folder shown when the user changed it, which
    /// may no longer be the tab's latest path.
    SetView {
        path: PathBuf,
        view: ViewConfig,
    },
    ApplyToSubfolders {
        tab: TabId,
    },
    Open {
        path: PathBuf,
    },
    OpenTerminal {
        dir: PathBuf,
    },
    /// Settings changed: new folders and the terminal follow them.
    SetConfig(Config),
}

#[derive(Debug)]
pub enum Event {
    DirStarted {
        tab: TabId,
        generation: u64,
        path: PathBuf,
        view: ViewConfig,
    },
    Batch {
        tab: TabId,
        generation: u64,
        entries: Vec<Entry>,
    },
    DirDone {
        tab: TabId,
        generation: u64,
    },
    DirError {
        tab: TabId,
        generation: u64,
        message: String,
    },
    Changed {
        tab: TabId,
        generation: u64,
        upsert: Vec<Entry>,
        removed: Vec<PathBuf>,
    },
    DirGone {
        tab: TabId,
        generation: u64,
        path: PathBuf,
        parent: Option<PathBuf>,
    },
    /// The watcher lost events (queue overflow): the whole folder, read again.
    Relisted {
        tab: TabId,
        generation: u64,
        entries: Vec<Entry>,
    },
    Notice(String),
}

pub struct Engine {
    tx: Sender<Command>,
}

type Stopper = Arc<Mutex<Option<(inotify::Watches, inotify::WatchDescriptor)>>>;

struct Tab {
    path: PathBuf,
    live: Arc<AtomicU64>,
    stop: Stopper,
}

impl Tab {
    /// Wakes the tab's watcher (removing its watch sends IN_IGNORED) so it exits.
    fn release(&self) {
        if let Some((mut w, wd)) = self.stop.lock().expect("stopper").take() {
            let _ = w.remove(wd);
        }
    }
}

impl Engine {
    pub fn start(store: ViewStore, cfg: Config) -> (Engine, Receiver<Event>) {
        let (tx, rx) = channel::<Command>();
        let (etx, erx) = channel::<Event>();
        std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || run(store, cfg, rx, etx))
            .expect("engine thread");
        (Engine { tx }, erx)
    }

    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}

enum Write {
    View(PathBuf, ViewConfig),
    Apply(PathBuf, Config),
}

/// The only thread that writes the view store, so writes keep their order;
/// a long "apply to subfolders" delays other writes, never navigation.
fn writer(db: PathBuf, rx: Receiver<Write>, out: Sender<Event>) {
    let Ok(store) = ViewStore::open(&db) else {
        return;
    };
    for w in rx {
        let msg = match w {
            Write::View(dir, v) => store
                .put(&dir, &v)
                .err()
                .map(|e| format!("View not saved: {e}")),
            Write::Apply(dir, cfg) => {
                let v = store.resolve(&dir, &cfg);
                Some(match store.apply_to_subfolders(&dir, &v) {
                    Ok(n) => format!("View applied to {n} folders"),
                    Err(e) => format!("Could not apply the view: {e}"),
                })
            }
        };
        if let Some(m) = msg {
            let _ = out.send(Event::Notice(m));
        }
    }
}

/// Nothing here touches the disk: a hung mount must not stall other tabs.
fn run(store: ViewStore, mut cfg: Config, rx: Receiver<Command>, out: Sender<Event>) {
    let db = store.path().to_path_buf();
    drop(store);
    let (wtx, wrx) = channel::<Write>();
    {
        let (db, out) = (db.clone(), out.clone());
        std::thread::spawn(move || writer(db, wrx, out));
    }
    let mut tabs: HashMap<TabId, Tab> = HashMap::new();
    let mut next_gen = 0u64;
    for cmd in rx {
        match cmd {
            Command::OpenDir { tab, path } => {
                next_gen += 1;
                open(&db, &cfg, &mut tabs, &out, tab, path, next_gen);
            }
            Command::Refresh { tab } => {
                if let Some(p) = tabs.get(&tab).map(|t| t.path.clone()) {
                    next_gen += 1;
                    open(&db, &cfg, &mut tabs, &out, tab, p, next_gen);
                }
            }
            Command::CloseTab { tab } => {
                if let Some(t) = tabs.remove(&tab) {
                    t.live.store(0, Ordering::SeqCst);
                    t.release();
                }
            }
            Command::SetView { path, view } => {
                let _ = wtx.send(Write::View(path, view));
            }
            Command::ApplyToSubfolders { tab } => {
                if let Some(t) = tabs.get(&tab) {
                    let _ = wtx.send(Write::Apply(t.path.clone(), cfg.clone()));
                }
            }
            Command::Open { path } => {
                if let Err(m) = crate::launch::open(&path) {
                    let _ = out.send(Event::Notice(m));
                }
            }
            Command::SetConfig(c) => cfg = c,
            Command::OpenTerminal { dir } => {
                if let Err(m) = crate::launch::open_terminal(&cfg, &dir) {
                    let _ = out.send(Event::Notice(m));
                }
            }
        }
    }
}

fn open(
    db: &std::path::Path,
    cfg: &Config,
    tabs: &mut HashMap<TabId, Tab>,
    out: &Sender<Event>,
    tab: TabId,
    path: PathBuf,
    generation: u64,
) {
    let (live, stop) = match tabs.get(&tab) {
        Some(t) => (t.live.clone(), t.stop.clone()),
        None => (Arc::new(AtomicU64::new(0)), Stopper::default()),
    };
    live.store(generation, Ordering::SeqCst);
    if let Some(t) = tabs.get(&tab) {
        t.release();
    }
    tabs.insert(
        tab,
        Tab {
            path: path.clone(),
            live: live.clone(),
            stop: stop.clone(),
        },
    );
    let (db, cfg) = (db.to_path_buf(), cfg.clone());
    let out = out.clone();
    std::thread::spawn(move || {
        let current = || live.load(Ordering::SeqCst) == generation;
        let mut view = ViewStore::open(&db)
            .map(|s| s.resolve(&path, &cfg))
            .unwrap_or_else(|_| cfg.default_view.clone());
        // Dotfiles are one setting for every folder (Ctrl+H), not per folder.
        view.show_hidden = cfg.default_view.show_hidden;
        if !current() {
            return;
        }
        let _ = out.send(Event::DirStarted {
            tab,
            generation,
            path: path.clone(),
            view,
        });
        let watcher = start_watch(&path, generation, &live, &stop);
        let mut dirs = vec![];
        let result = read_dir(&path, BATCH, |entries| {
            dirs.extend(entries.iter().filter(|e| e.is_dir()).cloned());
            current()
                && out
                    .send(Event::Batch {
                        tab,
                        generation,
                        entries,
                    })
                    .is_ok()
        });
        if !current() {
            return;
        }
        match result {
            Ok(()) => {
                let _ = out.send(Event::DirDone { tab, generation });
                if !remote_fs(&path) {
                    count_items(dirs, tab, generation, &current, &out, &db);
                }
            }
            Err(e) => {
                let _ = out.send(Event::DirError {
                    tab,
                    generation,
                    message: e.to_string(),
                });
                return;
            }
        }
        if let Some(ino) = watcher {
            watch(ino, tab, generation, path, live, out, &db);
        }
    });
}

/// Fills each folder's entry count and sends them as changes, 200 at a time.
fn count_items(
    mut dirs: Vec<Entry>,
    tab: TabId,
    generation: u64,
    current: &dyn Fn() -> bool,
    out: &Sender<Event>,
    db: &std::path::Path,
) {
    for chunk in dirs.chunks_mut(200) {
        if !current() {
            return;
        }
        for d in chunk.iter_mut() {
            d.items = std::fs::read_dir(&d.path).ok().map(|rd| rd.count() as u32);
        }
        let upsert = chunk.to_vec();
        let _ = out.send(Event::Changed {
            tab,
            generation,
            upsert,
            removed: vec![],
        });
    }
    // Then each folder's total size, one at a time, as `du` would; never
    // into another mount (/proc, a disk mounted here).
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &std::path::Path| std::fs::symlink_metadata(p).map(|m| m.dev()).ok();
    let here = dirs.first().and_then(|d| d.path.parent().and_then(dev));
    let Ok(cache) = files_core::sizes::SizeCache::open(db) else {
        return;
    };
    dirs.retain(|d| here.is_some() && dev(&d.path) == here);
    // What is known shows at once, however old; measuring then corrects it.
    let known: Vec<Entry> = dirs
        .iter_mut()
        .filter_map(|d| {
            d.deep = cache.get(&d.path).map(|k| k.0);
            d.deep.map(|_| d.clone())
        })
        .collect();
    if !known.is_empty() {
        let _ = out.send(Event::Changed {
            tab,
            generation,
            upsert: known,
            removed: vec![],
        });
    }
    let now = files_core::history::now();
    for d in &mut dirs {
        let Ok(n) = files_core::sizes::measure(&d.path, &cache, &|| !current(), now) else {
            return;
        };
        if d.deep == Some(n) {
            continue;
        }
        d.deep = Some(n);
        let _ = out.send(Event::Changed {
            tab,
            generation,
            upsert: vec![d.clone()],
            removed: vec![],
        });
    }
}

/// Network and FUSE file systems (rclone, sshfs, nfs, smb): listing each
/// folder there can mean a download, so nothing is counted.
fn remote_fs(path: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    // SAFETY: statfs fills `st` from a valid C string.
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return true;
    }
    const FUSE: i64 = 0x6573_5546;
    const NFS: i64 = 0x6969;
    const SMB: i64 = 0x517B;
    const CIFS: i64 = 0xFF53_4D42;
    const SMB2: i64 = 0xFE53_4D42;
    matches!(st.f_type as i64, FUSE | NFS | SMB | CIFS | SMB2)
}

/// Registered before listing, so nothing that changes meanwhile is missed.
fn start_watch(
    path: &std::path::Path,
    generation: u64,
    live: &AtomicU64,
    stop: &Stopper,
) -> Option<Inotify> {
    let ino = Inotify::init().ok()?;
    let mask = WatchMask::CREATE
        | WatchMask::DELETE
        | WatchMask::MODIFY
        | WatchMask::ATTRIB
        | WatchMask::CLOSE_WRITE
        | WatchMask::MOVED_FROM
        | WatchMask::MOVED_TO
        | WatchMask::DELETE_SELF
        | WatchMask::MOVE_SELF;
    let wd = ino.watches().add(path, mask).ok()?;
    let mut slot = stop.lock().expect("stopper");
    if live.load(Ordering::SeqCst) != generation {
        return None;
    } // moved on before we registered
    *slot = Some((ino.watches(), wd));
    Some(ino)
}

/// Blocks on inotify; exits when the tab moved on (checked after each wake-up).
fn watch(
    mut ino: Inotify,
    tab: TabId,
    generation: u64,
    path: PathBuf,
    live: Arc<AtomicU64>,
    out: Sender<Event>,
    db: &std::path::Path,
) {
    let mut buf = [0u8; 8192];
    let mut sizes: Option<files_core::sizes::SizeCache> = None;
    loop {
        let mut names: HashMap<PathBuf, bool> = HashMap::new(); // path -> still exists?
        let mut gone = false;
        let mut overflow = false;
        let Ok(events) = ino.read_events_blocking(&mut buf) else {
            return;
        };
        let mut take = |events: inotify::Events| {
            for ev in events {
                if ev
                    .mask
                    .intersects(EventMask::DELETE_SELF | EventMask::MOVE_SELF)
                {
                    gone = true;
                }
                if ev.mask.contains(EventMask::Q_OVERFLOW) {
                    overflow = true;
                }
                if let Some(n) = ev.name {
                    names.insert(
                        path.join(n),
                        !ev.mask
                            .intersects(EventMask::DELETE | EventMask::MOVED_FROM),
                    );
                }
            }
        };
        take(events);
        std::thread::sleep(Duration::from_millis(100)); // debounce: gather the burst
        if let Ok(more) = ino.read_events(&mut buf) {
            take(more);
        }
        if live.load(Ordering::SeqCst) != generation {
            return;
        }
        if gone {
            let _ = out.send(Event::DirGone {
                tab,
                generation,
                path: path.clone(),
                parent: path.parent().map(PathBuf::from),
            });
            return;
        }
        if overflow {
            let mut entries = vec![];
            let _ = read_dir(&path, BATCH, |b| {
                entries.extend(b);
                true
            });
            if out
                .send(Event::Relisted {
                    tab,
                    generation,
                    entries,
                })
                .is_err()
            {
                return;
            }
            continue;
        }
        // Something here changed: this folder and those above lose their size.
        if !names.is_empty() {
            if sizes.is_none() {
                sizes = files_core::sizes::SizeCache::open(db).ok();
            }
            if let Some(c) = &sizes {
                c.forget_up(&path);
            }
        }
        let (mut upsert, mut removed) = (vec![], vec![]);
        for (p, _) in names {
            if std::fs::symlink_metadata(&p).is_ok() {
                upsert.push(Entry::from_path(&p));
            } else {
                removed.push(p);
            }
        }
        if (!upsert.is_empty() || !removed.is_empty())
            && out
                .send(Event::Changed {
                    tab,
                    generation,
                    upsert,
                    removed,
                })
                .is_err()
        {
            return;
        }
    }
}
