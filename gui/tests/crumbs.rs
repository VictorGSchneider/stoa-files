use std::path::{Path, PathBuf};
use stoa_files::state::crumbs;

#[test]
fn every_folder_up_to_root_is_a_crumb() {
    let c = crumbs(Path::new("/home/u/Docs"));
    let names: Vec<&str> = c.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(names, ["/", "home", "u", "Docs"]);
    assert_eq!(c[2].1, PathBuf::from("/home/u"));
    assert_eq!(crumbs(Path::new("/")).len(), 1);
}

#[test]
fn a_dragged_header_lands_where_it_was_dropped() {
    use files_core::columns::ColumnId::*;
    use files_core::view::ViewConfig;
    let v = ViewConfig::default(); // Name 320, Size 90, Modified 140, Mime 160
    let ids = |v: &ViewConfig| {
        v.columns
            .iter()
            .filter(|c| c.visible)
            .map(|c| c.id)
            .collect::<Vec<_>>()
    };
    // Name dropped past the middle of Modified: after it.
    let w = stoa_files::state::drop_column(&v, 0, 8.0 + 320.0 + 130.0 + 100.0);
    assert_eq!(ids(&w), [Size, Modified, Name, Mime]);
    // Mime dropped at the far left: first.
    let w = stoa_files::state::drop_column(&v, 3, 0.0);
    assert_eq!(ids(&w), [Mime, Name, Size, Modified]);
}
