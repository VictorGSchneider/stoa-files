use files_core::spots::{Spot, Spots};
use std::path::PathBuf;

#[test]
fn a_folder_remembers_where_you_left_it() {
    let t = tempfile::tempdir().unwrap();
    let s = Spots::open(&t.path().join("views.db")).unwrap();
    let dir = PathBuf::from("/x/y");
    assert!(s.get(&dir).is_none());
    let spot = Spot {
        first: 40,
        selected: Some(PathBuf::from("/x/y/f 1")),
        open: vec![PathBuf::from("/x/y/a"), PathBuf::from("/x/y/a/b")],
    };
    s.save(&dir, &spot);
    assert_eq!(s.get(&dir), Some(spot));
    s.save(&dir, &Spot::default());
    assert_eq!(s.get(&dir), Some(Spot::default()));
}
