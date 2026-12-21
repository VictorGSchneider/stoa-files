use files_core::trash::{encode_path, trash_into};
use std::os::unix::ffi::OsStrExt;

#[test]
fn moves_the_file_and_writes_its_trashinfo_first() {
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("Trash");
    let f = t.path().join("a b.txt");
    std::fs::write(&f, b"x").unwrap();
    let to = trash_into(&f, &bin).unwrap();
    assert!(!f.exists());
    assert_eq!(to, bin.join("files/a b.txt"));
    assert_eq!(std::fs::read(&to).unwrap(), b"x");
    let info = std::fs::read_to_string(bin.join("info/a b.txt.trashinfo")).unwrap();
    let mut l = info.lines();
    assert_eq!(l.next(), Some("[Trash Info]"));
    assert_eq!(l.next().unwrap(), format!("Path={}", encode_path(&f)));
    let d = l.next().unwrap();
    assert!(
        d.starts_with("DeletionDate=") && d.len() == "DeletionDate=".len() + 19,
        "{d}"
    );
}

#[test]
fn same_name_twice_gets_a_new_name_and_folders_go_too() {
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("Trash");
    for _ in 0..2 {
        std::fs::create_dir(t.path().join("d")).unwrap();
        std::fs::write(t.path().join("d/in"), b"").unwrap();
        trash_into(&t.path().join("d"), &bin).unwrap();
    }
    assert!(bin.join("files/d/in").exists());
    assert!(bin.join("files/d.2/in").exists());
    assert!(bin.join("info/d.2.trashinfo").exists());
}

#[test]
fn paths_are_percent_encoded() {
    let p = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/tmp/a b%\xff/c-d_e.~"));
    assert_eq!(encode_path(p), "/tmp/a%20b%25%FF/c-d_e.~");
}

#[test]
fn a_missing_file_leaves_no_trashinfo_behind() {
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("Trash");
    assert!(trash_into(&t.path().join("nope"), &bin).is_err());
    assert_eq!(
        std::fs::read_dir(bin.join("info"))
            .map(|d| d.count())
            .unwrap_or(0),
        0
    );
}

#[test]
fn a_file_on_the_home_disk_goes_to_the_home_trash() {
    let t = tempfile::tempdir().unwrap();
    // SAFETY: the only test in this binary that reads the environment.
    unsafe { std::env::set_var("XDG_DATA_HOME", t.path().join("share")) };
    let f = t.path().join("f");
    std::fs::write(&f, b"").unwrap();
    let to = files_core::trash::trash(&f).unwrap();
    assert_eq!(to, t.path().join("share/Trash/files/f"));
}
