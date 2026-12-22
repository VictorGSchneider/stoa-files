use files_ops::{Choice, Hooks, Job, Options, Progress, run, run_with};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Every test gets its own Trash; the env var is process-wide, so tests that
/// trash run one at a time.
static ENV: Mutex<()> = Mutex::new(());

struct T {
    dir: tempfile::TempDir,
    _g: std::sync::MutexGuard<'static, ()>,
}
fn setup() -> T {
    let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    // SAFETY: serialised by ENV.
    unsafe { std::env::set_var("XDG_DATA_HOME", dir.path().join("share")) };
    fs::create_dir_all(dir.path().join("share")).unwrap();
    T { dir, _g: g }
}
impl T {
    fn p(&self, s: &str) -> PathBuf {
        self.dir.path().join(s)
    }
    fn file(&self, s: &str, body: &str) -> PathBuf {
        let p = self.p(s);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, body).unwrap();
        p
    }
    fn dir(&self, s: &str) -> PathBuf {
        let p = self.p(s);
        fs::create_dir_all(&p).unwrap();
        p
    }
}
fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap()
}

/// Answers conflicts from a script and records what happened.
#[derive(Default)]
struct Script {
    answers: Vec<(Choice, bool)>,
    asked: Vec<(PathBuf, bool)>,
    last: Option<Progress>,
    cancel_after_bytes: Option<u64>,
}
impl Hooks for Script {
    fn progress(&mut self, p: &Progress) {
        self.last = Some(p.clone());
    }
    fn conflict(&mut self, _src: &Path, dst: &Path, dir: bool) -> (Choice, bool) {
        self.asked.push((dst.to_path_buf(), dir));
        if self.answers.is_empty() {
            (Choice::Cancel, false)
        } else {
            self.answers.remove(0)
        }
    }
    fn cancelled(&self) -> bool {
        match (self.cancel_after_bytes, &self.last) {
            (Some(n), Some(p)) => p.done_bytes >= n,
            _ => false,
        }
    }
}

#[test]
fn copies_files_folders_and_links_with_progress() {
    let t = setup();
    let a = t.file("src/a.txt", "hello");
    let d = t.dir("src/tree");
    t.file("src/tree/inner/b.txt", "world!");
    std::os::unix::fs::symlink("inner/b.txt", d.join("link")).unwrap();
    fs::set_permissions(&a, fs::Permissions::from_mode(0o640)).unwrap();
    let dest = t.dir("dest");
    let mut s = Script::default();
    let r = run(
        &Job::Copy {
            sources: vec![a.clone(), d.clone()],
            dest: dest.clone(),
        },
        &mut s,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(read(&dest.join("a.txt")), "hello");
    assert_eq!(read(&dest.join("tree/inner/b.txt")), "world!");
    assert_eq!(
        fs::read_link(dest.join("tree/link")).unwrap(),
        Path::new("inner/b.txt")
    );
    assert_eq!(
        fs::metadata(dest.join("a.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o640
    );
    assert_eq!(
        fs::metadata(&a).unwrap().modified().unwrap(),
        fs::metadata(dest.join("a.txt"))
            .unwrap()
            .modified()
            .unwrap()
    );
    let p = s.last.unwrap();
    assert_eq!((p.done_bytes, p.total_bytes), (11, 11));
    assert_eq!(r.undo.made, vec![dest.join("a.txt"), dest.join("tree")]);
    assert!(a.exists() && d.exists());
}

#[test]
fn copy_into_its_own_folder_makes_a_numbered_copy_without_asking() {
    let t = setup();
    let a = t.file("a.txt", "x");
    let mut s = Script::default();
    let r = run(
        &Job::Copy {
            sources: vec![a.clone()],
            dest: t.p(""),
        },
        &mut s,
    );
    assert!(s.asked.is_empty());
    assert_eq!(read(&t.p("a (2).txt")), "x");
    assert_eq!(r.undo.made, vec![t.p("a (2).txt")]);
}

#[test]
fn a_folder_cannot_go_into_itself() {
    let t = setup();
    let d = t.dir("d");
    let sub = t.dir("d/sub");
    for job in [
        Job::Copy {
            sources: vec![d.clone()],
            dest: sub.clone(),
        },
        Job::Move {
            sources: vec![d.clone()],
            dest: sub.clone(),
        },
    ] {
        let r = run(&job, &mut Script::default());
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    }
    assert!(!sub.join("d").exists());
}

#[test]
fn moves_by_renaming_and_records_the_pairs() {
    let t = setup();
    let a = t.file("a.txt", "x");
    let dest = t.dir("dest");
    let r = run(
        &Job::Move {
            sources: vec![a.clone()],
            dest: dest.clone(),
        },
        &mut Script::default(),
    );
    assert!(!a.exists());
    assert_eq!(read(&dest.join("a.txt")), "x");
    assert_eq!(r.undo.moved, vec![(a, dest.join("a.txt"))]);
}

#[test]
fn moving_into_the_same_folder_does_nothing() {
    let t = setup();
    let a = t.file("a.txt", "x");
    let r = run(
        &Job::Move {
            sources: vec![a.clone()],
            dest: t.p(""),
        },
        &mut Script::default(),
    );
    assert!(r.errors.is_empty() && r.undo.moved.is_empty());
    assert_eq!(read(&a), "x");
}

#[test]
fn across_disks_a_move_copies_then_removes_the_source() {
    let t = setup();
    let d = t.dir("src/tree");
    t.file("src/tree/b.txt", "bee");
    let dest = t.dir("dest");
    let opts = Options { force_copy: true };
    let r = run_with(
        &Job::Move {
            sources: vec![d.clone()],
            dest: dest.clone(),
        },
        &mut Script::default(),
        opts,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(!d.exists());
    assert_eq!(read(&dest.join("tree/b.txt")), "bee");
}

#[test]
fn cancel_mid_file_leaves_no_half_copy() {
    let t = setup();
    let big = t.p("big.bin");
    fs::write(&big, vec![7u8; 5 << 20]).unwrap();
    let dest = t.dir("dest");
    let mut s = Script {
        cancel_after_bytes: Some(1),
        ..Default::default()
    };
    let r = run(
        &Job::Copy {
            sources: vec![big],
            dest: dest.clone(),
        },
        &mut s,
    );
    assert!(r.cancelled);
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0, "leftovers in dest");
    assert!(r.undo.made.is_empty());
}

#[test]
fn conflict_skip_keep_both_and_replace() {
    let t = setup();
    let dest = t.dir("dest");
    t.file("dest/a.txt", "old");
    let a = t.file("src/a.txt", "new");

    let mut s = Script {
        answers: vec![(Choice::Skip, false)],
        ..Default::default()
    };
    run(
        &Job::Copy {
            sources: vec![a.clone()],
            dest: dest.clone(),
        },
        &mut s,
    );
    assert_eq!(read(&dest.join("a.txt")), "old");
    assert_eq!(s.asked, vec![(dest.join("a.txt"), false)]);

    let mut s = Script {
        answers: vec![(Choice::KeepBoth, false)],
        ..Default::default()
    };
    run(
        &Job::Copy {
            sources: vec![a.clone()],
            dest: dest.clone(),
        },
        &mut s,
    );
    assert_eq!(read(&dest.join("a (2).txt")), "new");

    let mut s = Script {
        answers: vec![(Choice::Replace, false)],
        ..Default::default()
    };
    let r = run(
        &Job::Copy {
            sources: vec![a.clone()],
            dest: dest.clone(),
        },
        &mut s,
    );
    assert_eq!(read(&dest.join("a.txt")), "new");
    // The old one went to the Trash, and undo knows where.
    assert_eq!(r.undo.trashed.len(), 1);
    assert_eq!(r.undo.trashed[0].0, dest.join("a.txt"));
    assert_eq!(read(&r.undo.trashed[0].1), "old");
}

#[test]
fn for_all_answers_once() {
    let t = setup();
    let dest = t.dir("dest");
    t.file("dest/a", "1");
    t.file("dest/b", "2");
    let (a, b) = (t.file("src/a", "A"), t.file("src/b", "B"));
    let mut s = Script {
        answers: vec![(Choice::Skip, true)],
        ..Default::default()
    };
    run(
        &Job::Copy {
            sources: vec![a, b],
            dest: dest.clone(),
        },
        &mut s,
    );
    assert_eq!(s.asked.len(), 1);
    assert_eq!(
        (read(&dest.join("a")), read(&dest.join("b"))),
        ("1".into(), "2".into())
    );
}

#[test]
fn replace_on_folders_merges() {
    let t = setup();
    t.file("dest/d/keep.txt", "keep");
    t.file("dest/d/same.txt", "old");
    let d = t.dir("src/d");
    t.file("src/d/same.txt", "new");
    t.file("src/d/add.txt", "add");
    let mut s = Script {
        answers: vec![(Choice::Replace, false), (Choice::Replace, false)],
        ..Default::default()
    };
    let r = run(
        &Job::Move {
            sources: vec![d.clone()],
            dest: t.p("dest"),
        },
        &mut s,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(
        s.asked,
        vec![(t.p("dest/d"), true), (t.p("dest/d/same.txt"), false)]
    );
    assert_eq!(read(&t.p("dest/d/keep.txt")), "keep");
    assert_eq!(read(&t.p("dest/d/same.txt")), "new");
    assert_eq!(read(&t.p("dest/d/add.txt")), "add");
    assert!(!d.exists(), "the emptied source folder goes");
}

#[test]
fn cancel_in_the_conflict_dialog_stops_the_job() {
    let t = setup();
    let dest = t.dir("dest");
    t.file("dest/a", "1");
    let (a, b) = (t.file("src/a", "A"), t.file("src/b", "B"));
    let r = run(
        &Job::Copy {
            sources: vec![a, b],
            dest: dest.clone(),
        },
        &mut Script::default(),
    );
    assert!(r.cancelled);
    assert!(!dest.join("b").exists());
}

#[test]
fn trash_then_undo_restores() {
    let t = setup();
    let a = t.file("a.txt", "x");
    let r = run(&Job::Trash(vec![a.clone()]), &mut Script::default());
    assert!(!a.exists());
    assert_eq!(r.undo.trashed.len(), 1);
    let u = run(&Job::Undo(r.undo), &mut Script::default());
    assert!(u.errors.is_empty(), "{:?}", u.errors);
    assert_eq!(read(&a), "x");
}

#[test]
fn undo_of_a_copy_trashes_the_copies_and_restores_what_they_replaced() {
    let t = setup();
    let dest = t.dir("dest");
    t.file("dest/a", "old");
    let a = t.file("src/a", "new");
    let c = t.file("src/c", "c");
    let mut s = Script {
        answers: vec![(Choice::Replace, false)],
        ..Default::default()
    };
    let r = run(
        &Job::Copy {
            sources: vec![a, c],
            dest: dest.clone(),
        },
        &mut s,
    );
    let u = run(&Job::Undo(r.undo), &mut Script::default());
    assert!(u.errors.is_empty(), "{:?}", u.errors);
    assert_eq!(read(&dest.join("a")), "old");
    assert!(!dest.join("c").exists());
}

#[test]
fn undo_of_a_move_moves_back() {
    let t = setup();
    let a = t.file("src/a", "x");
    let dest = t.dir("dest");
    let r = run(
        &Job::Move {
            sources: vec![a.clone()],
            dest,
        },
        &mut Script::default(),
    );
    let u = run(&Job::Undo(r.undo), &mut Script::default());
    assert!(u.errors.is_empty(), "{:?}", u.errors);
    assert_eq!(read(&a), "x");
}

#[test]
fn the_queue_runs_jobs_on_its_thread_and_waits_for_answers() {
    let t = setup();
    let dest = t.dir("dest");
    t.file("dest/a", "old");
    let a = t.file("src/a", "new");
    let (q, events) = files_ops::Queue::start();
    let id = q.push(Job::Copy {
        sources: vec![a],
        dest: dest.clone(),
    });
    loop {
        match events
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
        {
            files_ops::OpEvent::Conflict { id: i, .. } => {
                assert_eq!(i, id);
                q.resolve(Choice::KeepBoth, false);
            }
            files_ops::OpEvent::Done { id: i, report } => {
                assert_eq!(i, id);
                assert!(report.errors.is_empty());
                break;
            }
            _ => {}
        }
    }
    assert_eq!(read(&dest.join("a (2)")), "new");
}
