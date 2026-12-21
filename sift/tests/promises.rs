//! stoa-sift's promises, ported from StoaLinux tests/stoa_sift_test.py.
use files_sift::*;
use std::path::{Path, PathBuf};

struct T {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    store: Store,
    later: f64,
}

fn setup() -> T {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let dir = base.join("in");
    std::fs::create_dir(&dir).unwrap();
    let store = Store {
        config: base.join("c/stoa/sift.json"),
        state: base.join("s/stoa/sift"),
        home: base.join("home"),
    };
    T {
        _tmp: tmp,
        dir,
        store,
        later: now() + 60.0,
    }
}

impl T {
    fn file(&self, name: &str, text: &str) -> PathBuf {
        let p = self.dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
    fn rule(&self) -> Rule {
        Rule {
            name: "r".into(),
            folder: self.dir.to_string_lossy().into(),
            types: vec!["pdf".into()],
            move_to: "Docs".into(),
            enabled: true,
            ..Rule::default()
        }
    }
    fn targets(&self, rules: &[Rule]) -> std::collections::BTreeMap<String, String> {
        plan(rules, &self.dir, self.later, &self.store.home)
            .into_iter()
            .filter(|s| s.rule.is_some())
            .map(|s| {
                (
                    name(&s.source),
                    s.target
                        .strip_prefix(&self.dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                )
            })
            .collect()
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}
fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn matches_only_what_fits() {
    let t = setup();
    for n in ["a.pdf", "b.PDF", "c.txt", ".hidden.pdf"] {
        t.file(n, "x");
    }
    std::fs::create_dir(t.dir.join("folder.pdf")).unwrap();
    std::os::unix::fs::symlink(t.dir.join("a.pdf"), t.dir.join("link.pdf")).unwrap();
    let got = t.targets(&[t.rule()]);
    assert_eq!(
        got.into_iter().collect::<Vec<_>>(),
        vec![
            ("a.pdf".into(), "Docs/a.pdf".into()),
            ("b.PDF".into(), "Docs/b.PDF".into())
        ]
    );
}

#[test]
fn never_overwrites() {
    let t = setup();
    t.file("a.pdf", "new");
    t.file("Docs/a.pdf", "old");
    let (done, problems) = t
        .store
        .run(&plan(&[t.rule()], &t.dir, t.later, &t.store.home));
    assert_eq!((done.len(), problems.len()), (1, 0));
    assert_eq!(read(&t.dir.join("Docs/a.pdf")), "old");
    assert_eq!(read(&t.dir.join("Docs/a (2).pdf")), "new");
}

#[test]
fn two_files_one_name() {
    let t = setup();
    t.file("a.pdf", "x");
    t.file("b.pdf", "x");
    let r = Rule {
        rename: "same".into(),
        ..t.rule()
    };
    let mut v: Vec<String> = t.targets(&[r]).into_values().collect();
    v.sort();
    assert_eq!(v, vec!["Docs/same (2).pdf", "Docs/same.pdf"]);
}

#[test]
fn renamed_in_place_stays_put() {
    let t = setup();
    t.file("a.pdf", "x");
    t.file("b.pdf", "x");
    let r = Rule {
        rename: "same".into(),
        move_to: "".into(),
        ..t.rule()
    };
    t.store.run(&plan(
        std::slice::from_ref(&r),
        &t.dir,
        t.later,
        &t.store.home,
    ));
    assert!(t.targets(&[r]).is_empty());
}

#[test]
fn leaves_unfinished_files() {
    let t = setup();
    t.file("a.pdf", "x");
    t.file("a.pdf.part", "x");
    t.file("b.pdf.crdownload", "x");
    let r = Rule {
        types: vec![],
        pattern: "*".into(),
        ..t.rule()
    };
    assert!(t.targets(&[r]).is_empty());
    t.file("fresh.pdf", "x");
    assert!(
        plan(&[t.rule()], &t.dir, now(), &t.store.home)
            .iter()
            .all(|s| s.rule.is_none())
    );
}

#[test]
fn undo_and_stays_undone() {
    let t = setup();
    let p = t.file("a.pdf", "mine");
    t.store.save(&[t.rule()]).unwrap();
    let (done, _) = t
        .store
        .run(&plan(&t.store.load(), &t.dir, t.later, &t.store.home));
    assert!(!p.exists());
    t.store.undo(&done[0].id).unwrap();
    assert_eq!(read(&p), "mine");
    assert!(t.store.undo(&done[0].id).is_err());
    let f = std::fs::File::options().write(true).open(&p).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1))
        .unwrap();
    assert!(t.store.run_enabled(-1.0).0.is_empty());
    assert!(p.exists());
    // … but a new download under the same name is filed.
    let log = t.store.state.join("journal.jsonl");
    let text = read(&log);
    let fixed: Vec<String> = text
        .lines()
        .map(|l| {
            let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
            if v["do"] == "undo" {
                v["at"] = 1.into();
            }
            v.to_string()
        })
        .collect();
    std::fs::write(&log, fixed.join("\n") + "\n").unwrap();
    assert_eq!(t.store.run_enabled(-1.0).0.len(), 1);
}

#[test]
fn copy_path_for_other_disks() {
    let t = setup();
    let (p, q) = (t.file("a.pdf", "data"), t.dir.join("b.pdf"));
    move_file(&p, &q, false).unwrap();
    assert_eq!(read(&q), "data");
    assert!(!p.exists());
    std::fs::write(&p, "other").unwrap();
    let e = move_file(&p, &q, false).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!((read(&p), read(&q)), ("other".into(), "data".into()));
}

#[test]
fn fields_and_tarballs() {
    let t = setup();
    let p = t.file("src.tar.gz", "x");
    let f = std::fs::File::options().write(true).open(&p).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    let r = Rule {
        types: vec!["archive".into()],
        rename: "{date} {name}".into(),
        move_to: "{type}/{year}".into(),
        ..t.rule()
    };
    let got = t.targets(&[r]);
    let s = &got["src.tar.gz"];
    assert!(
        s.starts_with("archive/2023/2023-11-1") && s.ends_with(" src.tar.gz"),
        "{s}"
    );
}

#[test]
fn bad_rules_are_refused() {
    let t = setup();
    let home = t.store.home.to_string_lossy().into_owned();
    let bad: Vec<Rule> = vec![
        Rule {
            types: vec![],
            ..t.rule()
        },
        Rule {
            move_to: "".into(),
            ..t.rule()
        },
        Rule {
            folder: "~".into(),
            ..t.rule()
        },
        Rule {
            folder: home,
            ..t.rule()
        },
        Rule {
            folder: "/".into(),
            ..t.rule()
        },
        Rule {
            rename: "a/b".into(),
            ..t.rule()
        },
        Rule {
            move_to: "{vendor}".into(),
            ..t.rule()
        },
        Rule {
            name: " ".into(),
            ..t.rule()
        },
    ];
    for r in bad {
        assert!(r.check(&t.store.home).is_err(), "{r:?}");
    }
    assert!(t.rule().check(&t.store.home).is_ok());
}

#[test]
fn draft_is_checked_and_off() {
    let home = Path::new("/home/u");
    let r = from_draft(
        r#"Sure:
{"name":"P","folder":"~/Downloads","types":["pdf"],"move_to":"~/Documents","enabled":true}"#,
        home,
    )
    .unwrap();
    assert!(!r.enabled);
    assert_eq!(r.folder, "~/Downloads");
    for bad in [
        "no idea",
        r#"{"error":"cannot"}"#,
        r#"{"name":"x","folder":"/","types":["pdf"],"move_to":"a"}"#,
    ] {
        assert!(from_draft(bad, home).is_err(), "{bad}");
    }
}

#[test]
fn reads_the_python_file() {
    let t = setup();
    std::fs::create_dir_all(t.store.config.parent().unwrap()).unwrap();
    std::fs::write(&t.store.config, r#"{"rules": [{"name": "PDFs", "folder": "~/Downloads", "types": ["pdf"], "pattern": "", "older_days": 0, "larger_mb": 0, "rename": "", "move_to": "~/Documents", "enabled": true, "id": "ab12cd34", "future": 1}]}"#).unwrap();
    let rules = t.store.load();
    assert_eq!(rules[0].id, "ab12cd34");
    assert_eq!(
        rules[0].sentence(&t.store.home),
        "When pdf in ~/Downloads: move it to ~/Documents."
    );
}

#[test]
fn fnmatch_like_python() {
    assert!(fnmatch("invoice-2024.pdf", "invoice*"));
    assert!(fnmatch("a.txt", "?.txt"));
    assert!(fnmatch("b1", "b[0-9]"));
    assert!(!fnmatch("b", "b[0-9]"));
    assert!(fnmatch("x[y", "x[y"));
}

#[test]
fn the_watcher_runs_on_a_change_again_once_settled_and_hourly() {
    let t = setup();
    t.store.save(&[t.rule()]).unwrap();
    let mut w = Watcher::default();
    // First look: the folder is new to it, so the rules run.
    t.file("a.pdf", "x");
    let (done, _) = w.tick(&t.store, 1000.0, -1.0).expect("first look runs");
    assert_eq!(done.len(), 1);
    // Nothing changed since (the move did touch the folder: one more run).
    let _ = w.tick(&t.store, 1001.0, -1.0);
    assert!(
        w.tick(&t.store, 1002.0, -1.0).is_none(),
        "quiet folder, too early"
    );
    // A new file changes the folder's mtime.
    std::thread::sleep(std::time::Duration::from_millis(20));
    t.file("b.pdf", "x");
    assert_eq!(w.tick(&t.store, 1003.0, -1.0).expect("change").0.len(), 1);
    let _ = w.tick(&t.store, 1004.0, -1.0);
    // The second look after settling, then the hourly one.
    assert!(
        w.tick(&t.store, 1004.0 + SETTLE + 2.0, -1.0).is_some(),
        "settle recheck"
    );
    assert!(w.tick(&t.store, 1004.0 + SETTLE + 3.0, -1.0).is_none());
    assert!(
        w.tick(&t.store, 1004.0 + SETTLE + 2.0 + 3600.0, -1.0)
            .is_some(),
        "hourly"
    );
}
