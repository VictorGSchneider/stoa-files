use files_core::footprint::*;
use std::path::Path;

fn big(p: &Path, mib: usize) {
    std::fs::write(p, vec![1u8; mib << 20]).unwrap();
}

#[test]
fn scan_sums_and_counts_hard_links_once() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    std::fs::create_dir_all(r.join("a/b")).unwrap();
    big(&r.join("a/b/large"), 2);
    std::fs::hard_link(r.join("a/b/large"), r.join("a/again")).unwrap();
    std::fs::write(r.join("small"), b"x").unwrap();
    let root = scan(r, &|| false).unwrap();
    let a = root.children.iter().find(|c| c.name() == "a").unwrap();
    assert!(a.size >= 2 << 20 && a.size < 3 << 20, "{}", a.size);
    assert!(root.small > 0, "the small file is summed, not listed");
    assert!(root.children.iter().all(|c| c.name() != "small"));
    assert_eq!(
        root.size,
        root.small + root.own + root.children.iter().map(|c| c.size).sum::<u64>()
    );
    assert!(scan(r, &|| true).is_err(), "cancelled");
}

#[test]
fn history_round_trip_in_the_python_format() {
    let t = tempfile::tempdir().unwrap();
    unsafe { std::env::set_var("XDG_STATE_HOME", t.path().join("state")) };
    let d = t.path().join("d");
    std::fs::create_dir_all(d.join("sub")).unwrap();
    big(&d.join("sub/f"), 11);
    let root = scan(&d, &|| false).unwrap();
    remember(&root, 1000.0).unwrap();
    let file = store(&d);
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(json["path"], d.to_str().unwrap());
    assert_eq!(json["scans"][0]["at"], 1000.0);
    assert!(json["scans"][0]["sizes"]["sub"].as_u64().unwrap() >= 11 << 20);
    assert!(json["scans"][0]["sizes"]["."].is_u64());
    let then = previous(&d, 1000.0 + 13.0 * 3600.0).unwrap();
    let sub = root.children.iter().find(|c| c.name() == "sub").unwrap();
    assert_eq!(change(sub, Some(&then)), Some(0));
}

#[test]
fn squarify_fills_the_box() {
    let r = squarify(&[6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0], 0.0, 0.0, 6.0, 4.0);
    let area: f64 = r.iter().map(|x| x.2 * x.3).sum();
    assert!((area - 24.0).abs() < 1e-6);
    assert!((r[0].2 * r[0].3 - 6.0).abs() < 1e-6);
    assert!(r.iter().all(|x| x.0 >= -1e-9
        && x.1 >= -1e-9
        && x.0 + x.2 <= 6.0 + 1e-9
        && x.1 + x.3 <= 4.0 + 1e-9));
}

#[test]
fn kinds_and_protection() {
    let n = |p: &str, dir: bool| Node {
        path: p.into(),
        is_dir: dir,
        ..Default::default()
    };
    assert_eq!(kind(&n("/x/model.gguf", false), "other"), "models");
    assert_eq!(kind(&n("/x/node_modules", true), "other"), "code");
    assert_eq!(kind(&n("/home/u/.cache", true), "other"), "cache");
    assert_eq!(kind(&n("/home/u/.thing", true), "other"), "apps");
    let home = Path::new("/home/u");
    assert_eq!(
        protected(Path::new("/home/u/.ssh"), Path::new("/home/u"), home),
        "your session or accounts depend on it"
    );
    assert_eq!(
        protected(Path::new("/etc"), Path::new("/"), home),
        "outside your home folder"
    );
    assert_eq!(
        protected(Path::new("/home/u/Videos/x"), Path::new("/home/u"), home),
        ""
    );
}

#[test]
fn tips_for_idle_build_folders() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("proj");
    std::fs::create_dir_all(p.join("target")).unwrap();
    std::fs::write(p.join("Cargo.toml"), b"").unwrap();
    big(&p.join("target/blob"), 51);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 86400);
    std::fs::File::open(p.join("target"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    let root = scan(t.path(), &|| false).unwrap();
    let tips = suggestions(&root);
    assert_eq!(tips.len(), 1);
    assert_eq!(tips[0].title, "Build folders of idle projects");
}
