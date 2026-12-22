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
    assert_eq!(
        to,
        files_core::trash::Trashed::Bin(t.path().join("share/Trash/files/f"))
    );
}

const MOUNTINFO: &str = "\
22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
90 22 0:50 / /home/u/Drive/VGS rw,nosuid,nodev,relatime shared:60 - fuse.rclone VGS: rw,user_id=1000
91 22 0:51 / /home/u/My\\040Cloud rw shared:61 - fuse.rclone box:sub/dir rw
";

#[test]
fn finds_the_rclone_remote_a_path_lives_on() {
    use files_core::trash::rclone_remote;
    let p = std::path::Path::new;
    assert_eq!(
        rclone_remote(MOUNTINFO, p("/home/u/Drive/VGS/a/b.pdf")).as_deref(),
        Some("VGS")
    );
    assert_eq!(
        rclone_remote(MOUNTINFO, p("/home/u/My Cloud/x")).as_deref(),
        Some("box")
    );
    assert_eq!(
        rclone_remote(MOUNTINFO, p("/home/u/Drive/VGSX/a")),
        None,
        "a prefix is not a parent"
    );
    assert_eq!(rclone_remote(MOUNTINFO, p("/home/u/doc.txt")), None);
}

#[test]
fn a_drive_remote_trashes_unless_told_not_to() {
    use files_core::trash::remote_has_trash;
    let conf = "[VGS]\ntype = drive\nscope = drive\ntoken = {\"x\":1}\n\n[off]\ntype = drive\nuse_trash = false\n\n[box]\ntype = sftp\n";
    assert!(remote_has_trash(conf, "VGS"));
    assert!(!remote_has_trash(conf, "off"));
    assert!(!remote_has_trash(conf, "box"));
    assert!(!remote_has_trash(conf, "missing"));
}

#[test]
fn restore_puts_it_back_and_drops_the_trashinfo() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("note.txt");
    std::fs::write(&f, "x").unwrap();
    let bin = t.path().join("bin");
    let in_bin = files_core::trash::trash_into(&f, &bin).unwrap();
    files_core::trash::restore(&in_bin, &f).unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "x");
    assert!(!bin.join("info/note.txt.trashinfo").exists());
    assert!(!in_bin.exists());
}

#[test]
fn restore_never_replaces_what_took_the_place() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("a");
    std::fs::write(&f, "old").unwrap();
    let in_bin = files_core::trash::trash_into(&f, &t.path().join("bin")).unwrap();
    std::fs::write(&f, "new").unwrap();
    assert!(files_core::trash::restore(&in_bin, &f).is_err());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "new");
    assert!(in_bin.exists());
}

#[test]
fn rename_noreplace_refuses_a_taken_name() {
    let t = tempfile::tempdir().unwrap();
    let (a, b) = (t.path().join("a"), t.path().join("b"));
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    assert!(files_core::fsx::rename_noreplace(&a, &b).is_err());
    std::fs::remove_file(&b).unwrap();
    files_core::fsx::rename_noreplace(&a, &b).unwrap();
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "a");
}
