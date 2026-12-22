use files_core::columns::{ColumnId, SortSpec, cell, natural_cmp, sort};
use files_core::entry::{Entry, Kind};
use files_core::mime::mime_of;
use std::ffi::OsStr;

fn ent(name: &str, kind: Kind, size: u64, mode: u32) -> Entry {
    let mut e = Entry::from_path(
        std::path::Path::new("/nonexistent-stoa")
            .join(name)
            .as_path(),
    );
    e.error = None;
    e.kind = kind;
    e.size = size;
    e.mode = mode;
    e
}

#[test]
fn natural_order() {
    let mut v = vec!["a10", "a2", "A1", "b"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, ["A1", "a2", "a10", "b"]);
}

#[test]
fn dirs_first() {
    let mut v = vec![
        ent("z", Kind::Dir, 0, 0),
        ent("a", Kind::File, 0, 0),
        ent("m", Kind::Dir, 0, 0),
    ];
    sort(
        &mut v,
        &SortSpec {
            col: ColumnId::Name,
            desc: true,
            dirs_first: true,
        },
    );
    let names: Vec<_> = v.iter().map(|e| e.display_name()).collect();
    assert_eq!(names, ["z", "m", "a"]);
}

#[test]
fn size_cell() {
    assert_eq!(
        cell(ColumnId::Size, &ent("f", Kind::File, 1536, 0)),
        "1.5 KiB"
    );
    assert_eq!(cell(ColumnId::Size, &ent("f", Kind::File, 0, 0)), "0 B");
    assert_eq!(cell(ColumnId::Size, &ent("d", Kind::Dir, 4096, 0)), "");
}

#[test]
fn perm_cell() {
    assert_eq!(
        cell(ColumnId::Permissions, &ent("f", Kind::File, 0, 0o100754)),
        "Owner: full · group: read & run · others: read"
    );
}

#[test]
fn date_cell() {
    let mut e = ent("f", Kind::File, 0, 0);
    e.mtime = 1_700_000_000;
    let s = cell(ColumnId::Modified, &e);
    let b = s.as_bytes();
    assert_eq!(s.len(), 16, "{s}");
    assert!(
        b[4] == b'-' && b[7] == b'-' && b[10] == b' ' && b[13] == b':',
        "{s}"
    );
    assert!(s.starts_with("2023-11-1"), "{s}");
}

#[test]
fn mime_pdf() {
    assert_eq!(mime_of(OsStr::new("x.PDF")), "application/pdf");
    assert_eq!(
        mime_of(OsStr::new("zzqq.unknownext")),
        "application/octet-stream"
    );
}

#[test]
fn deep_size_placeholder() {
    assert_eq!(cell(ColumnId::DeepSize, &ent("d", Kind::Dir, 0, 0)), "—");
}

#[test]
fn owner_names() {
    use files_core::users::{group_name, user_name};
    assert_eq!(user_name(0), "root");
    assert_eq!(group_name(0), "root");
    assert_eq!(user_name(4_000_000_000), "4000000000");
}

#[test]
fn folders_show_their_item_count() {
    use files_core::columns::{ColumnId, cell};
    let t = tempfile::tempdir().unwrap();
    let mut e = files_core::entry::Entry::from_path(t.path());
    assert_eq!(cell(ColumnId::Size, &e), "");
    e.items = Some(1);
    assert_eq!(cell(ColumnId::Size, &e), "1 item");
    e.items = Some(12);
    assert_eq!(cell(ColumnId::Size, &e), "12 items");
    assert_eq!(cell(ColumnId::Items, &e), "12");
}

#[test]
fn permissions_in_words() {
    use files_core::columns::human_perms;
    assert_eq!(
        human_perms(0o644, false),
        "Owner: read & write · others: read"
    );
    assert_eq!(
        human_perms(0o755, true),
        "Owner: full · others: read & open"
    );
    assert_eq!(human_perms(0o666, false), "Everyone: read & write");
    assert_eq!(
        human_perms(0o640, false),
        "Owner: read & write · group: read · others: no access"
    );
    assert_eq!(human_perms(0o700, false), "Owner: full · others: no access");
}

#[test]
fn folders_show_their_total_size_once_measured() {
    use files_core::columns::{ColumnId, SortSpec, cell, compare};
    let t = tempfile::tempdir().unwrap();
    let mut e = files_core::entry::Entry::from_path(t.path());
    assert_eq!(cell(ColumnId::DeepSize, &e), "—");
    e.items = Some(12);
    e.deep = Some(3 * 1024 * 1024);
    assert_eq!(cell(ColumnId::Size, &e), "3.0 MiB (12)");
    assert_eq!(cell(ColumnId::DeepSize, &e), "3.0 MiB");
    let mut small = e.clone();
    small.deep = Some(10);
    small.items = Some(500);
    let spec = SortSpec {
        col: ColumnId::Size,
        desc: false,
        dirs_first: true,
    };
    assert_eq!(
        compare(&spec, &small, &e),
        std::cmp::Ordering::Less,
        "bytes count, not items"
    );
}
