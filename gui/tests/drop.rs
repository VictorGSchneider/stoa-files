use std::path::{Path, PathBuf};
use stoa_files::state::drop_kind;

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}

#[test]
fn same_disk_moves_other_disk_copies() {
    let src = [p("/a/f")];
    assert_eq!(
        drop_kind(&src, Path::new("/b"), false, false, true),
        Some(true)
    );
    assert_eq!(
        drop_kind(&src, Path::new("/b"), false, false, false),
        Some(false)
    );
    assert_eq!(
        drop_kind(&src, Path::new("/b"), true, false, true),
        Some(false),
        "ctrl copies"
    );
    assert_eq!(
        drop_kind(&src, Path::new("/b"), false, true, false),
        Some(true),
        "shift moves"
    );
}

#[test]
fn no_drop_into_itself_or_where_it_already_is() {
    assert_eq!(
        drop_kind(&[p("/a/d")], Path::new("/a/d"), false, false, true),
        None
    );
    assert_eq!(
        drop_kind(&[p("/a/d")], Path::new("/a/d/x"), false, false, true),
        None
    );
    assert_eq!(
        drop_kind(&[p("/a/f")], Path::new("/a"), false, false, true),
        None
    );
    assert_eq!(
        drop_kind(&[p("/a/f")], Path::new("/a"), true, false, true),
        Some(false),
        "a copy next to it is fine"
    );
    assert_eq!(drop_kind(&[], Path::new("/a"), false, false, true), None);
}
