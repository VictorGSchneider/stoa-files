use files_app::engine::Event;
use files_core::entry::{Entry, Kind};
use files_core::view::ViewConfig;
use std::path::{Path, PathBuf};
use stoa_files::state::TabState;

fn fill(t: &mut TabState, dir: &str, names: &[(&str, Kind)]) {
    t.apply(Event::DirStarted {
        tab: 1,
        generation: 1,
        path: dir.into(),
        view: ViewConfig::default(),
    });
    let entries = names
        .iter()
        .map(|(n, k)| {
            let mut e = Entry::from_path(&Path::new(dir).join(n));
            e.error = None;
            e.kind = *k;
            e
        })
        .collect();
    t.apply(Event::Batch {
        tab: 1,
        generation: 1,
        entries,
    });
}

#[test]
fn an_expanded_folder_shows_its_rows_under_it() {
    let mut t = TabState::new(PathBuf::from("/x"));
    fill(&mut t, "/x", &[("a", Kind::Dir), ("b", Kind::File)]);
    assert_eq!(t.len(), 2);
    t.expand(7, PathBuf::from("/x/a"));
    fill(
        t.branch_mut(7).unwrap(),
        "/x/a",
        &[("p", Kind::File), ("q", Kind::File)],
    );
    assert!(t.is_expanded(Path::new("/x/a")));
    assert_eq!(t.len(), 4);
    let rows: Vec<(String, usize)> = (0..4)
        .map(|i| {
            let (e, d) = t.at(i).unwrap();
            (e.display_name(), d)
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("a".into(), 0),
            ("p".into(), 1),
            ("q".into(), 1),
            ("b".into(), 0)
        ]
    );
    t.select(2);
    assert_eq!(t.targets(), vec![PathBuf::from("/x/a/q")]);
    assert_eq!(t.collapse(Path::new("/x/a")), vec![7]);
    assert_eq!(t.len(), 2);
}
