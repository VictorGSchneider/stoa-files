use files_core::columns::ColumnId;
use files_core::view::ViewConfig;
use stoa_files::state::{new_folder_name, sorted_by};

#[test]
fn new_folder_names_never_clash() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(new_folder_name(t.path()), t.path().join("New folder"));
    std::fs::create_dir(t.path().join("New folder")).unwrap();
    std::fs::write(t.path().join("New folder 2"), b"").unwrap();
    assert_eq!(new_folder_name(t.path()), t.path().join("New folder 3"));
}

#[test]
fn sort_from_the_menu() {
    let v = sorted_by(&ViewConfig::default(), ColumnId::Size);
    assert_eq!(v.sort.col, ColumnId::Size);
    assert!(v.sort.desc, "biggest first, as Phosphor does");
    let n = sorted_by(&v, ColumnId::Name);
    assert_eq!(n.sort.col, ColumnId::Name);
    assert!(!n.sort.desc);
}
