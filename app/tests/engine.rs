use files_app::engine::{Command, Engine, Event};
use files_app::launch::terminal_command;
use files_core::config::Config;
use files_core::view::ViewStore;
use std::sync::mpsc::Receiver;
use std::time::Duration;

fn start(t: &std::path::Path) -> (Engine, Receiver<Event>) {
    Engine::start(ViewStore::open(&t.join("v.db")).unwrap(), Config::default())
}

fn until(rx: &Receiver<Event>, f: impl Fn(&Event) -> bool) -> Vec<Event> {
    let mut seen = vec![];
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(2)) {
        let stop = f(&e);
        seen.push(e);
        if stop {
            return seen;
        }
    }
    panic!("timed out; saw {} events", seen.len());
}

#[test]
fn open_streams_batches() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    for i in 0..1200 {
        std::fs::write(d.join(format!("f{i}")), b"").unwrap();
    }
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir { tab: 1, path: d });
    let ev = until(&rx, |e| matches!(e, Event::DirDone { .. }));
    let g0 = match &ev[0] {
        Event::DirStarted { generation, .. } => *generation,
        _ => panic!("first is not DirStarted"),
    };
    let batches: Vec<_> = ev
        .iter()
        .filter_map(|e| match e {
            Event::Batch {
                generation,
                entries,
                ..
            } => Some((*generation, entries.len())),
            _ => None,
        })
        .collect();
    assert!(batches.len() >= 2);
    assert!(batches.iter().all(|b| b.0 == g0));
    assert_eq!(batches.iter().map(|b| b.1).sum::<usize>(), 1200);
}

#[test]
fn stale_gen() {
    let t = tempfile::tempdir().unwrap();
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: t.path().into(),
    });
    e.send(Command::OpenDir {
        tab: 1,
        path: t.path().into(),
    });
    let ev = until(&rx, |e| {
        matches!(e, Event::DirStarted { generation: 2, .. })
    });
    assert!(matches!(
        ev.last(),
        Some(Event::DirStarted { generation: 2, .. })
    ));
    let after = until(&rx, |e| matches!(e, Event::DirDone { generation: 2, .. }));
    assert!(
        after
            .iter()
            .all(|e| !matches!(e, Event::Batch { generation: 1, .. }))
    );
}

#[test]
fn watch_create() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    std::fs::write(d.join("new"), b"x").unwrap();
    let ev = until(&rx, |e| matches!(e, Event::Changed { .. }));
    let Some(Event::Changed { upsert, .. }) = ev.last() else {
        unreachable!()
    };
    assert!(upsert.iter().any(|x| x.display_name() == "new"));
}

#[test]
fn dir_gone() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    std::fs::remove_dir(&d).unwrap();
    let ev = until(&rx, |e| matches!(e, Event::DirGone { .. }));
    assert!(matches!(
        ev.last(),
        Some(Event::DirGone {
            parent: Some(_),
            ..
        })
    ));
}

#[test]
fn terminal_order() {
    let only_foot = |b: &str| b == "foot";
    let cfg = Config::default();
    unsafe { std::env::remove_var("TERMINAL") };
    assert_eq!(terminal_command(&cfg, only_foot).unwrap()[0], "foot");
    unsafe { std::env::set_var("TERMINAL", "kitty") };
    assert_eq!(
        terminal_command(&cfg, |b| b == "kitty" || b == "foot").unwrap()[0],
        "kitty"
    );
    let fixed = Config {
        terminal: Some("konsole".into()),
        ..Config::default()
    };
    assert_eq!(terminal_command(&fixed, |_| true).unwrap()[0], "konsole");
}

#[test]
fn many_navigations_keep_watching() {
    let t = tempfile::tempdir().unwrap();
    let (e, rx) = start(t.path());
    let mut last = t.path().to_path_buf();
    for i in 0..1100 {
        last = t.path().join(format!("d{i}"));
        std::fs::create_dir(&last).unwrap();
        e.send(Command::OpenDir {
            tab: 1,
            path: last.clone(),
        });
        until(&rx, |e| matches!(e, Event::DirDone { .. }));
    }
    std::thread::sleep(Duration::from_millis(50));
    std::fs::write(last.join("new"), b"x").unwrap();
    until(&rx, |e| matches!(e, Event::Changed { .. }));
}

#[test]
fn dir_gone_carries_generation() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    std::fs::remove_dir(&d).unwrap();
    let ev = until(&rx, |e| matches!(e, Event::DirGone { .. }));
    assert!(matches!(
        ev.last(),
        Some(Event::DirGone { generation: 1, .. })
    ));
}

#[test]
fn apply_does_not_block_navigation() {
    let t = tempfile::tempdir().unwrap();
    let big = t.path().join("big");
    for i in 0..4000 {
        std::fs::create_dir_all(big.join(format!("d{i}/x"))).unwrap();
    }
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: big.clone(),
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    e.send(Command::ApplyToSubfolders { tab: 1 });
    let started = std::time::Instant::now();
    e.send(Command::OpenDir {
        tab: 2,
        path: t.path().into(),
    });
    until(&rx, |e| matches!(e, Event::DirStarted { tab: 2, .. }));
    assert!(
        started.elapsed().as_millis() < 100,
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn expand_path_input() {
    use files_app::launch::expand_input;
    let home = std::path::Path::new("/home/u");
    let cur = std::path::Path::new("/srv/x");
    assert_eq!(
        expand_input("~/Docs", home, cur),
        std::path::PathBuf::from("/home/u/Docs")
    );
    assert_eq!(
        expand_input("~", home, cur),
        std::path::PathBuf::from("/home/u")
    );
    assert_eq!(
        expand_input("sub", home, cur),
        std::path::PathBuf::from("/srv/x/sub")
    );
    assert_eq!(
        expand_input("..", home, cur),
        std::path::PathBuf::from("/srv")
    );
    assert_eq!(
        expand_input("/abs", home, cur),
        std::path::PathBuf::from("/abs")
    );
}

#[test]
fn view_set_during_navigation_stays_with_its_folder() {
    let t = tempfile::tempdir().unwrap();
    let (a, b) = (t.path().join("a"), t.path().join("b"));
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: a.clone(),
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    // The user leaves `a` and, before `b` shows up, changes the view they still see.
    e.send(Command::OpenDir {
        tab: 1,
        path: b.clone(),
    });
    let v = files_core::view::ViewConfig {
        mode: files_core::view::ViewMode::Compact,
        ..Default::default()
    };
    e.send(Command::SetView {
        path: a.clone(),
        view: v,
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    let view_of = |p: &std::path::Path| {
        e.send(Command::OpenDir {
            tab: 1,
            path: p.to_path_buf(),
        });
        let ev = until(&rx, |e| matches!(e, Event::DirStarted { .. }));
        match ev.into_iter().last() {
            Some(Event::DirStarted { view, .. }) => view.mode,
            _ => unreachable!(),
        }
    };
    assert_eq!(view_of(&b), files_core::view::ViewMode::List);
    assert_eq!(view_of(&a), files_core::view::ViewMode::Compact);
}

#[test]
fn folders_get_their_item_count_after_the_listing() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir_all(d.join("sub")).unwrap();
    for n in ["a", "b", ".c"] {
        std::fs::write(d.join("sub").join(n), b"").unwrap();
    }
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    let ev = until(
        &rx,
        |e| matches!(e, Event::Changed { upsert, .. } if upsert.iter().any(|x| x.items.is_some())),
    );
    let Some(Event::Changed { upsert, .. }) = ev.last() else {
        unreachable!()
    };
    let sub = upsert.iter().find(|x| x.display_name() == "sub").unwrap();
    assert_eq!(sub.items, Some(3));
}

#[test]
fn dotfiles_follow_the_global_setting_not_the_folder() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    let (e, rx) = start(t.path());
    let v = files_core::view::ViewConfig {
        show_hidden: true,
        ..Default::default()
    };
    e.send(Command::SetView {
        path: d.clone(),
        view: v,
    });
    std::thread::sleep(Duration::from_millis(200));
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    let ev = until(&rx, |e| matches!(e, Event::DirStarted { .. }));
    let Some(Event::DirStarted { view, .. }) = ev.last() else {
        unreachable!()
    };
    assert!(
        !view.show_hidden,
        "the folder's own choice should not count"
    );
}

#[test]
fn folders_get_their_total_size_after_the_count() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir_all(d.join("sub/deeper")).unwrap();
    std::fs::write(d.join("sub/a"), vec![0u8; 3000]).unwrap();
    std::fs::write(d.join("sub/deeper/b"), vec![0u8; 5000]).unwrap();
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    let ev = until(
        &rx,
        |e| matches!(e, Event::Changed { upsert, .. } if upsert.iter().any(|x| x.deep.is_some())),
    );
    let Some(Event::Changed { upsert, .. }) = ev.last() else {
        unreachable!()
    };
    let sub = upsert.iter().find(|x| x.display_name() == "sub").unwrap();
    assert!(sub.deep.unwrap() >= 8000, "{:?}", sub.deep);
    assert_eq!(sub.items, Some(2), "the count stays");
}

#[test]
fn a_change_in_the_open_folder_drops_the_sizes_above_it() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    let cache = files_core::sizes::SizeCache::open(&t.path().join("v.db")).unwrap();
    cache.put(&d, 7, 0, files_core::history::now());
    cache.put(t.path(), 7, 0, files_core::history::now());
    let (e, rx) = start(t.path());
    e.send(Command::OpenDir {
        tab: 1,
        path: d.clone(),
    });
    until(&rx, |e| matches!(e, Event::DirDone { .. }));
    std::fs::write(d.join("new"), b"x").unwrap();
    until(&rx, |e| matches!(e, Event::Changed { .. }));
    assert!(cache.get(&d).is_none() && cache.get(t.path()).is_none());
}
