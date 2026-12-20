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
    OpenDir { tab: TabId, path: PathBuf },
    Refresh { tab: TabId },
    CloseTab { tab: TabId },
    SetView { tab: TabId, view: ViewConfig },
    ApplyToSubfolders { tab: TabId },
    Open { path: PathBuf },
    OpenTerminal { dir: PathBuf },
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
        path: PathBuf,
        parent: Option<PathBuf>,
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

fn run(store: ViewStore, cfg: Config, rx: Receiver<Command>, out: Sender<Event>) {
    let mut tabs: HashMap<TabId, Tab> = HashMap::new();
    let mut next_gen = 0u64;
    for cmd in rx {
        match cmd {
            Command::OpenDir { tab, path } => {
                next_gen += 1;
                open(&store, &cfg, &mut tabs, &out, tab, path, next_gen);
            }
            Command::Refresh { tab } => {
                if let Some(p) = tabs.get(&tab).map(|t| t.path.clone()) {
                    next_gen += 1;
                    open(&store, &cfg, &mut tabs, &out, tab, p, next_gen);
                }
            }
            Command::CloseTab { tab } => {
                if let Some(t) = tabs.remove(&tab) {
                    t.live.store(0, Ordering::SeqCst);
                    t.release();
                }
            }
            Command::SetView { tab, view } => {
                if let Some(t) = tabs.get(&tab)
                    && let Err(e) = store.put(&t.path, &view)
                {
                    let _ = out.send(Event::Notice(format!("View not saved: {e}")));
                }
            }
            Command::ApplyToSubfolders { tab } => {
                if let Some(t) = tabs.get(&tab) {
                    let v = store.resolve(&t.path, &cfg);
                    let msg = match store.apply_to_subfolders(&t.path, &v) {
                        Ok(n) => format!("View applied to {n} folders"),
                        Err(e) => format!("Could not apply the view: {e}"),
                    };
                    let _ = out.send(Event::Notice(msg));
                }
            }
            Command::Open { path } => {
                if let Err(m) = crate::launch::open(&path) {
                    let _ = out.send(Event::Notice(m));
                }
            }
            Command::OpenTerminal { dir } => {
                if let Err(m) = crate::launch::open_terminal(&cfg, &dir) {
                    let _ = out.send(Event::Notice(m));
                }
            }
        }
    }
}

fn open(
    store: &ViewStore,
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
    let view = store.resolve(&path, cfg);
    let _ = out.send(Event::DirStarted {
        tab,
        generation,
        path: path.clone(),
        view,
    });
    let out = out.clone();
    std::thread::spawn(move || {
        let current = || live.load(Ordering::SeqCst) == generation;
        let watcher = start_watch(&path, generation, &live, &stop);
        let result = read_dir(&path, BATCH, |entries| {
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
            watch(ino, tab, generation, path, live, out);
        }
    });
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
) {
    let mut buf = [0u8; 8192];
    loop {
        let mut names: HashMap<PathBuf, bool> = HashMap::new(); // path -> still exists?
        let mut gone = false;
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
                path: path.clone(),
                parent: path.parent().map(PathBuf::from),
            });
            return;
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
