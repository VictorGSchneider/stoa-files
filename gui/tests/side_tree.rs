use std::path::PathBuf;
use stoa_files::state::SideTree;

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}

#[test]
fn an_open_folder_lists_its_subfolders_under_it() {
    let places = vec![p("/h"), p("/m")];
    let mut t = SideTree::default();
    t.open(p("/h"));
    t.loaded(p("/h"), vec![p("/h/a"), p("/h/b")]);
    t.open(p("/h/a"));
    t.loaded(p("/h/a"), vec![p("/h/a/x")]);
    let rows: Vec<(PathBuf, usize, Option<usize>)> = t
        .rows(&places)
        .into_iter()
        .map(|r| (r.path, r.depth, r.place))
        .collect();
    assert_eq!(
        rows,
        vec![
            (p("/h"), 0, Some(0)),
            (p("/h/a"), 1, None),
            (p("/h/a/x"), 2, None),
            (p("/h/b"), 1, None),
            (p("/m"), 0, Some(1)),
        ]
    );
    assert!(t.is_open(&p("/h/a")));
    t.close(&p("/h"));
    assert_eq!(t.rows(&places).len(), 2);
    assert!(
        !t.is_open(&p("/h/a")),
        "closing a folder closes what was open inside"
    );
}
