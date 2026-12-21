use files_app::engine::Event;
use files_core::entry::{Entry, Kind};
use files_core::view::ViewConfig;
use std::path::{Path, PathBuf};
use stoa_files::state::{TabState, columns_fit, middle, tag};

fn ent(dir: &Path, name: &str, kind: Kind) -> Entry {
    let mut e = Entry::from_path(&dir.join(name));
    e.error = None;
    e.kind = kind;
    e
}

fn loaded(path: &str, names: &[(&str, Kind)]) -> TabState {
    let mut t = TabState::new(PathBuf::from(path));
    t.apply(Event::DirStarted {
        tab: 1,
        generation: 1,
        path: path.into(),
        view: ViewConfig::default(),
    });
    let entries = names
        .iter()
        .map(|(n, k)| ent(Path::new(path), n, *k))
        .collect();
    t.apply(Event::Batch {
        tab: 1,
        generation: 1,
        entries,
    });
    t
}

#[test]
fn cursor_on_a_folder_asks_to_open_it_and_a_file_closes_the_rest() {
    let mut t = loaded("/r", &[("a", Kind::Dir), ("f.txt", Kind::File)]);
    let m = t.cursor(0, 0);
    assert_eq!(m.open, Some(PathBuf::from("/r/a")));
    t.open_child(7, PathBuf::from("/r/a"));
    assert_eq!(t.children.len(), 1);
    assert_eq!(t.deepest(), Path::new("/r/a"));
    let m = t.cursor(0, 1);
    assert_eq!(m.open, None);
    assert_eq!(
        m.closed,
        vec![7],
        "the column of `a` goes, and its watch with it"
    );
    assert!(t.children.is_empty());
}

#[test]
fn events_reach_their_column() {
    let mut t = loaded("/r", &[("a", Kind::Dir)]);
    t.cursor(0, 0);
    t.open_child(7, PathBuf::from("/r/a"));
    let c = t.child_mut(7).unwrap();
    c.apply(Event::DirStarted {
        tab: 7,
        generation: 3,
        path: "/r/a".into(),
        view: ViewConfig::default(),
    });
    c.apply(Event::Batch {
        tab: 7,
        generation: 3,
        entries: vec![ent(Path::new("/r/a"), "x", Kind::File)],
    });
    assert_eq!(t.col(1).rows.len(), 1);
    assert!(t.child_mut(99).is_none());
}

#[test]
fn moving_into_and_out_of_columns() {
    let mut t = loaded("/r", &[("a", Kind::Dir)]);
    t.cursor(0, 0);
    t.open_child(7, PathBuf::from("/r/a"));
    assert!(t.enter(), "focus goes into the child column");
    assert_eq!(t.focus, 1);
    assert!(!t.enter(), "no column to the right");
    assert!(t.leave());
    assert_eq!(t.focus, 0);
    assert_eq!(t.children.len(), 1, "leaving keeps the child shown");
    assert_eq!(t.reset_columns(), vec![7]);
    assert_eq!(t.focus, 0);
}

#[test]
fn widths_like_phosphor() {
    assert_eq!(columns_fit(1000.0), (4, 250.0));
    assert_eq!(columns_fit(100.0), (1, 100.0));
}

#[test]
fn names_cut_in_the_middle() {
    assert_eq!(middle("short", 20), "short");
    let m = middle("emu-launch-params.protobuf", 18);
    assert_eq!(m.chars().count(), 18);
    assert!(m.ends_with("protobuf") && m.contains('…'), "{m}");
}

#[test]
fn tags() {
    let d = Path::new("/r");
    assert_eq!(tag(&ent(d, "x", Kind::Dir)), "dir");
    assert_eq!(tag(&ent(d, "a.png", Kind::File)), "img");
    assert_eq!(tag(&ent(d, "a.rs", Kind::File)), "src");
    assert_eq!(tag(&ent(d, "a.tar.gz", Kind::File)), "arc");
    assert_eq!(tag(&ent(d, "id.pub", Kind::File)), "key");
    assert_eq!(tag(&ent(d, "notes.md", Kind::File)), "txt");
}

#[test]
fn short_sizes_like_phosphor() {
    use stoa_files::state::short_size;
    assert_eq!(short_size(26), "26B");
    assert_eq!(short_size(1_700), "1.7K");
    assert_eq!(short_size(217 * 1024), "217K");
    assert_eq!(short_size(3_100_000), "3.0M");
    assert_eq!(short_size(240 * 1024 * 1024 * 1024), "240G");
}

#[test]
fn selection_follows_a_rename_once_the_folder_reports_it() {
    let mut t = loaded("/r", &[("a.txt", Kind::File), ("z.txt", Kind::File)]);
    t.select(0);
    t.select_path(PathBuf::from("/r/b.txt"));
    t.apply(Event::Changed {
        tab: 1,
        generation: 1,
        upsert: vec![ent(Path::new("/r"), "b.txt", Kind::File)],
        removed: vec![PathBuf::from("/r/a.txt")],
    });
    assert_eq!(
        t.selected_entry().map(|e| e.path.clone()),
        Some(PathBuf::from("/r/b.txt"))
    );
}
