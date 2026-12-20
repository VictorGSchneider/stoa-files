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
