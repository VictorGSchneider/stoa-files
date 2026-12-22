use files_app::engine::Event;
use files_core::entry::{Entry, Kind};
use files_core::view::ViewConfig;
use std::path::{Path, PathBuf};
use stoa_files::state::TabState;

fn tab(names: &[&str]) -> TabState {
    let mut t = TabState::new(PathBuf::from("/x"));
    t.apply(Event::DirStarted {
        tab: 1,
        generation: 1,
        path: "/x".into(),
        view: ViewConfig::default(),
    });
    let entries = names
        .iter()
        .map(|n| {
            let mut e = Entry::from_path(&Path::new("/x").join(n));
            e.error = None;
            e.kind = Kind::File;
            e
        })
        .collect();
    t.apply(Event::Batch {
        tab: 1,
        generation: 1,
        entries,
    });
    t
}
fn p(n: &str) -> PathBuf {
    Path::new("/x").join(n)
}

#[test]
fn the_cursor_alone_is_the_selection() {
    let mut t = tab(&["a", "b", "c"]);
    assert!(t.targets().is_empty());
    t.select(1);
    assert_eq!(t.targets(), vec![p("b")]);
}

#[test]
fn ctrl_toggles_shift_extends_ctrl_a_marks_all() {
    let mut t = tab(&["a", "b", "c", "d"]);
    t.select(0);
    t.toggle_mark(2);
    assert_eq!(t.targets(), vec![p("a"), p("c")]);
    assert!(t.is_marked(0) && t.is_marked(2) && !t.is_marked(1));
    t.toggle_mark(2);
    assert_eq!(t.targets(), vec![p("a")]);
    t.select(1);
    t.extend_to(3);
    assert_eq!(t.targets(), vec![p("b"), p("c"), p("d")]);
    t.mark_all();
    assert_eq!(t.targets().len(), 4);
    t.clear_marks();
    assert_eq!(t.targets(), vec![p("d")], "the cursor stays where it went");
}

#[test]
fn a_new_folder_clears_the_marks() {
    let mut t = tab(&["a", "b"]);
    t.mark_all();
    t.apply(Event::DirStarted {
        tab: 1,
        generation: 2,
        path: "/y".into(),
        view: ViewConfig::default(),
    });
    assert!(t.targets().is_empty());
}

#[test]
fn scroll_stays_inside_a_list_that_shrank() {
    let names: Vec<String> = (0..50).map(|i| format!("f{i:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut t = tab(&refs);
    t.first = 40;
    t.clamp_first(20, 1);
    assert_eq!(t.first, 30, "the last page stays full");
    let mut small = tab(&["a", "b"]);
    small.first = 40;
    small.clamp_first(20, 4);
    assert_eq!(small.first, 0);
}
