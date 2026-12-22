use files_core::places::{PlaceKind, places_from};
use std::path::Path;

const USER_DIRS: &str = "# comment\nXDG_DOCUMENTS_DIR=\"$HOME/Documentos\"\nXDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_DESKTOP_DIR=\"$HOME/\"\n";
const BOOKMARKS: &str = "file:///srv/a%20b nome\nfile:///opt\nsftp://host/x\n";
const MOUNTS: &str = "\
22 1 0:21 / /proc rw - proc proc rw
23 1 0:22 / /sys rw - sysfs sysfs rw
24 1 0:23 / /tmp rw - tmpfs tmpfs rw
30 1 259:2 / / rw - btrfs /dev/nvme0n1p2 rw
31 30 0:40 / /home/u/Drive/VGS rw - fuse.rclone gdrive: rw
32 30 8:1 / /mnt/hd1 rw - ext4 /dev/sda1 rw
33 30 0:41 / /run/user/1000/doc rw - fuse.portal portal rw
";

fn find(v: &[files_core::places::Place], p: &str) -> Option<PlaceKind> {
    v.iter().find(|x| x.path == Path::new(p)).map(|x| x.kind)
}

#[test]
fn reads_all_sources() {
    let v = places_from(Path::new("/home/u"), USER_DIRS, BOOKMARKS, MOUNTS);
    assert_eq!(v[0].kind, PlaceKind::Home);
    assert_eq!(find(&v, "/home/u/Documentos"), Some(PlaceKind::XdgDir));
    assert_eq!(find(&v, "/home/u/Downloads"), Some(PlaceKind::XdgDir));
    let b = v.iter().find(|x| x.path == Path::new("/srv/a b")).unwrap();
    assert_eq!((b.kind, b.name.as_str()), (PlaceKind::Bookmark, "nome"));
    assert_eq!(find(&v, "/opt"), Some(PlaceKind::Bookmark));
    assert_eq!(find(&v, "/home/u/Drive/VGS"), Some(PlaceKind::Mount));
    assert_eq!(find(&v, "/mnt/hd1"), Some(PlaceKind::Mount));
    assert!(v.iter().any(|x| x.kind == PlaceKind::Trash));
}

#[test]
fn skips_noise() {
    let v = places_from(Path::new("/home/u"), USER_DIRS, BOOKMARKS, MOUNTS);
    for p in ["/proc", "/sys", "/tmp", "/", "/run/user/1000/doc"] {
        assert_eq!(find(&v, p), None, "{p}");
    }
    assert!(
        !v.iter()
            .any(|x| x.path.to_string_lossy().starts_with("sftp"))
    );
    assert_eq!(
        v.iter().filter(|x| x.path == Path::new("/home/u")).count(),
        1,
        "$HOME/ is not a second entry"
    );
}

#[test]
fn removing_a_bookmark_keeps_the_others() {
    let text = "file:///home/u/a%20b Docs\nfile:///home/u/c\nsftp://host/x\n";
    let out = files_core::places::without_bookmark(text, std::path::Path::new("/home/u/a b"));
    assert_eq!(out, "file:///home/u/c\nsftp://host/x\n");
}
