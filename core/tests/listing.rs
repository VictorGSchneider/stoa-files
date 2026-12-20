use files_core::entry::{Entry, Kind};
use files_core::listing::read_dir;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;

fn all(dir: &std::path::Path, batch: usize) -> (Vec<usize>, Vec<Entry>) {
    let (mut sizes, mut out) = (vec![], vec![]);
    read_dir(dir, batch, |b| {
        sizes.push(b.len());
        out.extend(b);
        true
    })
    .unwrap();
    (sizes, out)
}

#[test]
fn lists_all_in_batches() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..1234 {
        std::fs::write(d.path().join(format!("f{i}")), b"").unwrap();
    }
    let (sizes, out) = all(d.path(), 500);
    assert_eq!(sizes, vec![500, 500, 234]);
    assert_eq!(
        out.iter()
            .map(|e| e.name.clone())
            .collect::<HashSet<_>>()
            .len(),
        1234
    );
}

#[test]
fn cancel_stops() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..20 {
        std::fs::write(d.path().join(format!("f{i}")), b"").unwrap();
    }
    let mut calls = 0;
    read_dir(d.path(), 5, |_| {
        calls += 1;
        false
    })
    .unwrap();
    assert_eq!(calls, 1);
}

#[test]
fn broken_symlink_listed() {
    let d = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(d.path().join("nope"), d.path().join("l")).unwrap();
    let (_, out) = all(d.path(), 10);
    assert!(matches!(out[0].kind, Kind::Symlink { broken: true, .. }));
}

#[test]
fn unreadable_subdir_listed() {
    let d = tempfile::tempdir().unwrap();
    let s = d.path().join("locked");
    std::fs::create_dir(&s).unwrap();
    std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (_, out) = all(d.path(), 10);
    std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(out[0].kind, Kind::Dir));
}

#[test]
fn non_utf8_name() {
    let d = tempfile::tempdir().unwrap();
    let name = OsStr::from_bytes(b"a\xffb");
    std::fs::write(d.path().join(name), b"").unwrap();
    let (_, out) = all(d.path(), 10);
    assert_eq!(out[0].path.file_name().unwrap().as_bytes(), b"a\xffb");
    assert!(out[0].display_name().contains("a\u{FFFD}b"));
}

#[test]
fn hidden_flag() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(".x"), b"").unwrap();
    assert!(all(d.path(), 10).1[0].hidden);
}
