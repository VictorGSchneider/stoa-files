use files_app::engine::Event;
use files_core::columns::ColumnId;
use files_core::entry::Entry;
use files_core::view::ViewConfig;
use std::path::{Path, PathBuf};
use stoa_files::state::TabState;

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}

#[test]
fn history_back_forward() {
    let mut t = TabState::new(p("/a"));
    t.navigate(p("/b"));
    t.navigate(p("/c"));
    assert_eq!(t.go_back(), Some(p("/b")));
    assert_eq!(t.go_back(), Some(p("/a")));
    assert_eq!(t.go_back(), None);
    assert_eq!(t.go_forward(), Some(p("/b")));
    t.navigate(p("/d"));
    assert_eq!(t.go_forward(), None);
    assert_eq!(t.cur, p("/d"));
}

#[test]
fn sort_click() {
    let t = TabState::new(p("/a"));
    let v = t.sort_by_visible_column(1); // default columns: Name, Size, Modified, Mime
    assert_eq!(v.sort.col, ColumnId::Size);
    assert!(!v.sort.desc);
    let mut t2 = TabState::new(p("/a"));
    t2.view = v;
    assert!(
        t2.sort_by_visible_column(1).sort.desc,
        "second click reverses"
    );
}

#[test]
fn stale_gen_ignored() {
    let mut t = TabState::new(p("/a"));
    t.apply(Event::DirStarted {
        tab: 1,
        generation: 5,
        path: p("/a"),
        view: ViewConfig::default(),
    });
    let e = Entry::from_path(Path::new("/nonexistent-stoa/x"));
    assert!(!t.apply(Event::Batch {
        tab: 1,
        generation: 4,
        entries: vec![e.clone()]
    }));
    assert_eq!(t.rows.len(), 0);
    assert!(t.apply(Event::Batch {
        tab: 1,
        generation: 5,
        entries: vec![e]
    }));
    assert_eq!(t.rows.len(), 1);
}

#[test]
fn fuzzy_subsequence() {
    use stoa_files::state::fuzzy;
    assert!(fuzzy("shf", "Show hidden files"));
    assert!(fuzzy("", "anything"));
    assert!(fuzzy("DOC", "Go to Documents"));
    assert!(!fuzzy("xyz", "Show hidden files"));
    assert!(!fuzzy("fs", "s f")); // order matters
}

#[test]
fn column_choices_toggle_and_move() {
    use files_core::columns::ColumnId;
    use stoa_files::state::{all_columns, move_column, toggle_column};
    let v = ViewConfig::default();
    let all = all_columns(&v);
    assert_eq!(all.len(), 12);
    assert_eq!(all[0].id, ColumnId::Name);
    assert!(!all[4].visible); // first column not in the default view
    let v2 = toggle_column(&v, 4);
    assert!(all_columns(&v2)[4].visible);
    let v3 = move_column(&v, 1, -1);
    assert_eq!(v3.columns[0].id, ColumnId::Size);
    assert_eq!(
        move_column(&v, 0, -1),
        ViewConfig {
            columns: all_columns(&v),
            ..v.clone()
        }
    );
}
