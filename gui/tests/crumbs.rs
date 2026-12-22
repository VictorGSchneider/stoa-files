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
