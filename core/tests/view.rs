use files_core::config::Config;
use files_core::view::{ViewConfig, ViewMode, ViewStore};
use std::fs;

fn store(d: &std::path::Path) -> ViewStore {
    ViewStore::open(&d.join("views.db")).unwrap()
}
fn icons() -> ViewConfig {
    ViewConfig {
        mode: ViewMode::Icons,
        ..ViewConfig::default()
    }
}

#[test]
fn fixed_per_folder() {
    let t = tempfile::tempdir().unwrap();
    let (a, b, c) = (t.path().join("a"), t.path().join("b"), t.path().join("c"));
    for p in [&a, &b, &c] {
        fs::create_dir(p).unwrap();
    }
    let s = store(t.path());
    s.put(&a, &ViewConfig::default()).unwrap();
    s.put(&b, &icons()).unwrap();
    assert_eq!(s.get(&a).unwrap().mode, ViewMode::List);
    assert_eq!(s.get(&b).unwrap().mode, ViewMode::Icons);
    assert!(s.get(&c).is_none());
}

#[test]
fn follows_rename() {
    let t = tempfile::tempdir().unwrap();
    let (a, a2) = (t.path().join("a"), t.path().join("a2"));
    fs::create_dir(&a).unwrap();
    let s = store(t.path());
    s.put(&a, &icons()).unwrap();
    fs::rename(&a, &a2).unwrap();
    assert_eq!(s.get(&a2).unwrap().mode, ViewMode::Icons);
}

#[test]
fn inode_reuse_is_new() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a");
    fs::create_dir(&a).unwrap();
    let s = store(t.path());
    s.put(&a, &icons()).unwrap();
    fs::remove_dir(&a).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100)); // btime differs even if the inode is reused
    fs::create_dir(&a).unwrap();
    assert!(s.get(&a).is_none());
}

#[test]
fn apply_to_subfolders() {
    let t = tempfile::tempdir().unwrap();
    let (a, a2) = (t.path().join("a"), t.path().join("a2"));
    fs::create_dir_all(a.join("x/y")).unwrap();
    fs::create_dir(&a2).unwrap();
    std::os::unix::fs::symlink(&a2, a.join("l")).unwrap();
    let s = store(t.path());
    assert_eq!(s.apply_to_subfolders(&a, &icons()).unwrap(), 2);
    assert_eq!(s.get(&a.join("x/y")).unwrap().mode, ViewMode::Icons);
    assert!(s.get(&a2).is_none());
}

#[test]
fn config_roundtrip() {
    let t = tempfile::tempdir().unwrap();
    unsafe { std::env::set_var("XDG_CONFIG_HOME", t.path()) };
    let c = Config {
        phosphor: true,
        terminal: Some("foot".into()),
        ..Config::default()
    };
    c.save().unwrap();
    let back = Config::load();
    assert!(back.phosphor);
    assert_eq!(back.terminal.as_deref(), Some("foot"));
}
